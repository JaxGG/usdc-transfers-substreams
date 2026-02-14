#[allow(unused)]
mod pb;
mod abi;
use pb::mydata::v1 as mydata;

use substreams::Hex;
use substreams_ethereum::pb::eth::v2::Block;
use substreams_ethereum::rpc::RpcBatch;

#[allow(unused_imports)]
use num_traits::cast::ToPrimitive;
use num_bigint::BigUint;

substreams_ethereum::init!();

// ERC-20 Transfer(address,address,uint256) event signature
const TRANSFER_TOPIC: &str = "ddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef";

const CONTRACT_ADDRESS: &[u8] = &hex_literal::hex!("8ac76a51cc950d9822d68b83fe1ad97b32cd580d");

struct TransferInfo {
    from: String,
    to: String,
    amount: String,
    tx_hash: String,
    block_number: u64,
    log_index: u64,
    from_bytes: Vec<u8>,
    to_bytes: Vec<u8>,
}

#[substreams::handlers::map]
fn map_my_data(blk: Block) -> Result<mydata::MyData, substreams::errors::Error> {
    let contract_address = CONTRACT_ADDRESS.to_vec();

    let transfer_sig = Hex::decode(TRANSFER_TOPIC)
        .expect("Could not decode transfer topic");

    let block_number = blk.number;

    // Step 1: Collect all transfer info
    let transfer_infos: Vec<TransferInfo> = blk
        .transaction_traces
        .into_iter()
        .flat_map(|tx| {
            let tx_hash = Hex::encode(&tx.hash);
            tx.receipt
                .into_iter()
                .flat_map(|receipt| receipt.logs)
                .filter(|log| log.address == contract_address)
                .filter(|log| log.topics.len() >= 3 && log.topics[0] == transfer_sig)
                .map(|log| {
                    let from_bytes = log.topics[1][12..].to_vec();
                    let to_bytes = log.topics[2][12..].to_vec();
                    TransferInfo {
                        from: format!("0x{}", Hex::encode(&from_bytes)),
                        to: format!("0x{}", Hex::encode(&to_bytes)),
                        amount: BigUint::from_bytes_be(&log.data).to_string(),
                        tx_hash: tx_hash.clone(),
                        block_number,
                        log_index: log.block_index as u64,
                        from_bytes,
                        to_bytes,
                    }
                })
                .collect::<Vec<_>>()
        })
        .collect();

    if transfer_infos.is_empty() {
        return Ok(mydata::MyData { transfers: vec![] });
    }

    // Step 2: Batch all balanceOf calls in one RPC request
    // Each transfer needs 2 calls: balanceOf(from) + balanceOf(to)
    let mut batch = RpcBatch::new();
    for info in &transfer_infos {
        batch = batch
            .add(
                abi::erc20::functions::BalanceOf { owner: info.from_bytes.clone() },
                CONTRACT_ADDRESS.to_vec(),
            )
            .add(
                abi::erc20::functions::BalanceOf { owner: info.to_bytes.clone() },
                CONTRACT_ADDRESS.to_vec(),
            );
    }

    let responses = match batch.execute() {
        Ok(batch_response) => batch_response.responses,
        Err(e) => {
            substreams::log::info!("RPC batch failed: {}", e);
            vec![]
        }
    };

    // Step 3: Build transfers with balances from batch response
    let transfers: Vec<mydata::Transfer> = transfer_infos
        .into_iter()
        .enumerate()
        .map(|(i, info)| {
            let from_balance = responses
                .get(i * 2)
                .and_then(|r| RpcBatch::decode::<_, abi::erc20::functions::BalanceOf>(r))
                .map(|b| b.to_string())
                .unwrap_or_default();

            let to_balance = responses
                .get(i * 2 + 1)
                .and_then(|r| RpcBatch::decode::<_, abi::erc20::functions::BalanceOf>(r))
                .map(|b| b.to_string())
                .unwrap_or_default();

            mydata::Transfer {
                from: info.from,
                to: info.to,
                amount: info.amount,
                tx_hash: info.tx_hash,
                block_number: info.block_number,
                log_index: info.log_index,
                from_balance,
                to_balance,
            }
        })
        .collect();

    Ok(mydata::MyData { transfers })
}

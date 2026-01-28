#[allow(unused)]
mod pb;
use pb::mydata::v1 as mydata;

use substreams::Hex;
use substreams_ethereum::pb::eth::v2::Block;

#[allow(unused_imports)]
use num_traits::cast::ToPrimitive;

use crate::pb::mydata::v1::Log;

substreams_ethereum::init!();

#[substreams::handlers::map]
fn map_my_data(blk: Block) -> Result<mydata::MyData, substreams::errors::Error> {
    let mut my_data = mydata::MyData::default();

    // Get bytes from the string contract address
    let contract_address = match Hex::decode("0x8ac76a51cc950d9822d68b83fe1ad97b32cd580d") {
        Ok(address) => address,
        Err(_) => panic!("Could not decode address"),
    };

    // Retrieve all the logs from the blocks
    let logs: Vec<Log> = blk
        .transaction_traces
        .into_iter() // Iterate over the transactions of the block
        .filter_map(|transaction| transaction.receipt)
        .flat_map(|receipt| receipt.logs) // Get all logs from receipts
        .filter(|log| log.address == contract_address) // Filter logs from the contract address
        .map(|log| Log {
            address: log.address,
            topics: log.topics,
            data: log.data,
        })
        .collect();

    my_data.logs = logs;

    Ok(my_data)
}

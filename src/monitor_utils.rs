use anyhow::{anyhow, Error, Result};
use fs_extra::dir::get_size;
use futures::stream::TryStreamExt;
use libc::{clock_gettime, timespec, CLOCK_PROCESS_CPUTIME_ID};
use netlink_packet_route::link::LinkAttribute;
use rtnetlink::new_connection;
use std::{mem, path::Path};

pub fn get_cpu_time_clock() -> f64 {
    let mut ts: timespec = unsafe { mem::zeroed() };
    let ret = unsafe { clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &mut ts) };
    if ret != 0 {
        eprintln!("Failed to get process CPU time");
        0.0
    } else {
        ts.tv_sec as f64 + ts.tv_nsec as f64 / 1_000_000_000.0
    }
}

pub async fn show_if_stats(iface_name: &str) -> Result<(u64, u64)> {
    let (connection, handle, _) = new_connection().map_err(Error::from)?;
    tokio::spawn(connection);

    let mut links = handle
        .link()
        .get()
        .match_name(iface_name.to_string())
        .execute();

    if let Some(link) = links.try_next().await? {
        let mut rx_bytes = None;
        let mut tx_bytes = None;
        let mut rx_packets = None;
        let mut tx_packets = None;

        for nla in link.attributes {
            match nla {
                LinkAttribute::Stats64(data) => {
                    rx_packets = Some(data.rx_packets);
                    tx_packets = Some(data.tx_packets);
                    rx_bytes = Some(data.rx_bytes);
                    tx_bytes = Some(data.tx_bytes);
                }
                LinkAttribute::Stats(data) => {
                    rx_packets = Some(data.rx_packets as u64);
                    tx_packets = Some(data.tx_packets as u64);
                    rx_bytes = Some(data.rx_bytes as u64);
                    tx_bytes = Some(data.tx_bytes as u64);
                }
                _ => {}
            }
        }

        // if let (Some(rx_bytes), Some(tx_bytes), Some(rx_packets), Some(tx_packets)) =
        if let (Some(rx_bytes), Some(tx_bytes), _, _) = (rx_bytes, tx_bytes, rx_packets, tx_packets)
        {
            // println!("RX bytes:              {:?} B", rx_bytes);
            // println!("TX bytes:              {:?} B", tx_bytes);
            // println!("RX packets:            {:?} pkt", rx_packets);
            // println!("TX packets:            {:?} pkt", tx_packets);

            Ok((rx_bytes, tx_bytes))
        } else {
            println!(" No statistics available");
            Err(anyhow!("No statistics available"))
        }
    } else {
        log::error!("LinkMessage not found");
        Err(anyhow!("LinkMessage not found"))
    }
}

pub fn compute_disk_usage() -> Result<u64> {
    let mut disk_size = 0;

    for entry in std::fs::read_dir("/")? {
        let entry = entry?;
        if entry.path() == Path::new("/dev")
            || entry.path() == Path::new("/host")
            || entry.path() == Path::new("/proc")
        {
            continue;
        }

        if let Ok(entry_size) = get_size(entry.path()) {
            disk_size += entry_size;
        } else {
            log::error!("Failed to get size of {:?}", entry.path());
        }
    }
    Ok(disk_size)
}

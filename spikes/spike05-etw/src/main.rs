//! Spike 05: ETW via ferrisetw — read per-process network bytes.
//! Must run elevated (Administrator).
//! Provider: Microsoft-Windows-Kernel-Network {7DD42A49-5329-4832-8DFD-43D979153A88}

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn main() {
    println!("=== Spike 05: ETW Kernel-Network ===");
    println!("Requires Administrator privileges.\n");

    if let Err(e) = run_etw() {
        eprintln!("ETW spike failed: {e}");
        eprintln!("If ACCESS_DENIED, re-run as Administrator.");
        std::process::exit(1);
    }
}

fn run_etw() -> Result<(), Box<dyn std::error::Error>> {
    use ferrisetw::provider::Provider;
    use ferrisetw::schema_locator::SchemaLocator;
    use ferrisetw::trace::UserTrace;
    use ferrisetw::EventRecord;

    // bytes per PID: (sent, received)
    let stats: Arc<Mutex<HashMap<u32, (u64, u64)>>> = Arc::new(Mutex::new(HashMap::new()));
    let stats_cb = stats.clone();

    let provider = Provider::by_guid("7dd42a49-5329-4832-8dfd-43d979153a88")
        .add_callback(move |record: &EventRecord, schema_locator: &SchemaLocator| {
            let eid = record.event_id();
            if matches!(eid, 10 | 11 | 26 | 27) {
                if let Ok(schema) = schema_locator.event_schema(record) {
                    let parser = ferrisetw::parser::Parser::create(record, &schema);
                    let size: u32 = parser.try_parse("size").unwrap_or(0);
                    if size > 0 {
                        let pid = record.process_id();
                        let mut map = stats_cb.lock().unwrap();
                        let e = map.entry(pid).or_insert((0, 0));
                        if eid == 10 || eid == 26 {
                            e.0 += size as u64;
                        } else {
                            e.1 += size as u64;
                        }
                    }
                }
            }
        })
        .build();

    let trace = UserTrace::new()
        .named(String::from("RadialGuardSpikeETW"))
        .enable(provider)
        .start_and_process()
        .map_err(|e| format!("Trace start failed: {e:?}"))?;

    println!("Collecting network events for 15 seconds...");
    std::thread::sleep(Duration::from_secs(15));
    trace.stop().map_err(|e| format!("Trace stop failed: {e:?}"))?;

    let map = stats.lock().unwrap();
    if map.is_empty() {
        println!("\nNo network events captured (may need admin or no traffic).");
    } else {
        println!("\n{:<10} {:>14} {:>14}", "PID", "Sent (bytes)", "Recv (bytes)");
        println!("{}", "-".repeat(40));
        let mut sorted: Vec<_> = map.iter().collect();
        sorted.sort_by(|a, b| (b.1 .0 + b.1 .1).cmp(&(a.1 .0 + a.1 .1)));
        for (pid, (s, r)) in &sorted {
            println!("{:<10} {:>14} {:>14}", pid, s, r);
        }
    }
    println!("\nETW spike completed.");
    Ok(())
}

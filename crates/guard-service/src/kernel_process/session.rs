use super::payload;
use crate::event_hub::EventHub;
use crate::paths::log_msg;
use ferrisetw::parser::Parser;
use ferrisetw::provider::Provider;
use ferrisetw::schema_locator::SchemaLocator;
use ferrisetw::trace::{stop_trace_by_name, UserTrace};
use ferrisetw::EventRecord;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const TRACE_NAME: &str = "RadialGuardKernelProcess";
const PROVIDER_GUID: &str = "22fb2cd6-0e7b-422b-a0c7-2fad1fd0e716";
const PROCESS_KEYWORD: u64 = 0x10;

pub(crate) struct KernelProcessSession {
    trace: Option<UserTrace>,
}

impl KernelProcessSession {
    pub(crate) fn start(log_path: PathBuf, events: EventHub) -> Result<Self, String> {
        let _ = stop_trace_by_name(TRACE_NAME);
        let starts = Arc::new(Mutex::new(HashMap::<u32, u64>::new()));
        let callback_starts = Arc::clone(&starts);
        let provider = Provider::by_guid(PROVIDER_GUID)
            .any(PROCESS_KEYWORD)
            .add_callback(move |record: &EventRecord, locator: &SchemaLocator| {
                let event_id = record.event_id();
                if !matches!(event_id, 1 | 2) {
                    return;
                }
                let Ok(schema) = locator.event_schema(record) else {
                    return;
                };
                let parser = Parser::create(record, &schema);
                let event = payload::parse_record(
                    event_id,
                    &parser,
                    record.raw_timestamp() as u64,
                    &mut callback_starts
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()),
                );
                if let Some(event) = event {
                    events.publish(event);
                }
            })
            .build();

        match UserTrace::new()
            .named(TRACE_NAME.into())
            .enable(provider)
            .start_and_process()
        {
            Ok(trace) => {
                log_msg(&log_path, "Kernel-process ETW session started");
                Ok(Self { trace: Some(trace) })
            }
            Err(error) => {
                let msg = format!("Kernel-process ETW start failed: {error:?}");
                log_msg(&log_path, &msg);
                Err(msg)
            }
        }
    }

    pub(crate) fn stop(mut self) {
        if let Some(trace) = self.trace.take() {
            let _ = trace.stop();
        }
    }
}

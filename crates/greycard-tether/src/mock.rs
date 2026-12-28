//! A camera that follows a script.

use std::collections::VecDeque;
use std::time::Duration;

use crate::codes::response;
use crate::transport::{Command, Data, Event, Response, Transport};
use crate::wire::Params;
use crate::{Error, Result};

/// One transaction expected, and what it is answered with.
pub struct Step {
    operation: u16,
    params: Vec<u32>,
    sent: Option<Vec<u8>>,
    data: Option<Vec<u8>>,
    code: u16,
}

impl Step {
    pub fn ok(operation: u16, params: &[u32]) -> Step {
        Step::refused(operation, params, response::OK)
    }

    pub fn refused(operation: u16, params: &[u32], code: u16) -> Step {
        Step {
            operation,
            params: params.to_vec(),
            sent: None,
            data: None,
            code,
        }
    }

    pub fn data(operation: u16, params: &[u32], data: Vec<u8>) -> Step {
        Step {
            data: Some(data),
            ..Step::ok(operation, params)
        }
    }

    pub fn sent(operation: u16, params: &[u32], sent: Vec<u8>) -> Step {
        Step {
            sent: Some(sent),
            ..Step::ok(operation, params)
        }
    }

    pub fn answered(self, code: u16) -> Step {
        Step { code, ..self }
    }
}

pub struct Mock {
    steps: VecDeque<Step>,
    pub transactions: Vec<u32>,
    pub own_session: bool,
}

impl Mock {
    pub fn new(steps: impl IntoIterator<Item = Step>) -> Mock {
        Mock {
            steps: steps.into_iter().collect(),
            transactions: Vec::new(),
            own_session: false,
        }
    }

    pub fn push(&mut self, steps: impl IntoIterator<Item = Step>) {
        self.steps.extend(steps);
    }

    /// Everything in the script happened.
    pub fn finished(&self) {
        assert!(
            self.steps.is_empty(),
            "{} steps left, {:#06x} next",
            self.steps.len(),
            self.steps[0].operation
        );
    }
}

impl Transport for Mock {
    fn transact(&mut self, command: &Command, data: Data<'_>) -> Result<Response> {
        self.transactions.push(command.transaction);
        let step = self
            .steps
            .pop_front()
            .unwrap_or_else(|| panic!("the script is over, and {command:x?} was asked"));
        assert_eq!(
            (command.operation, command.params.as_slice()),
            (step.operation, step.params.as_slice()),
            "asked {command:x?} where the script has {:#06x} {:x?}",
            step.operation,
            step.params
        );
        match data {
            Data::Out(sent) => assert_eq!(Some(sent), step.sent.as_deref(), "{command:x?}"),
            Data::In { sink, limit } => {
                assert!(step.sent.is_none());
                if let Some(data) = &step.data {
                    if data.len() as u64 > limit {
                        return Err(Error::TooLarge(limit));
                    }
                    sink.write_all(data).map_err(Error::Write)?;
                }
            }
            Data::None => assert!(step.sent.is_none() && step.data.is_none(), "{command:x?}"),
        }
        Ok(Response {
            code: step.code,
            params: Params::default(),
        })
    }

    fn next_event(&mut self, _wait: Duration) -> Result<Option<Event>> {
        Ok(None)
    }

    fn reset(&mut self) -> Result<()> {
        Ok(())
    }

    fn manages_session(&self) -> bool {
        self.own_session
    }
}

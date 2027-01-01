//! A joined server that weapon starts by a command needs a Unix system. Elsewhere its entry is read, and
//! the first question is refused.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::audit::Audit;
use crate::config::RemoteMcp;
use crate::transport::Transport;

#[derive(Clone, Debug, Default)]
pub struct Programs;

pub(crate) struct Refused;

impl Programs {
    pub(crate) fn way(&self, _: &RemoteMcp, _: &[PathBuf], _: &Audit, _: &str) -> Refused {
        Refused
    }

    pub fn end(&self) {}
}

impl Transport for Refused {
    fn request(&mut self, _: &str, _: Value) -> Result<Value, String> {
        Err("a server that is a program needs a Unix system".into())
    }
}

pub(crate) fn find(program: &str, _: &str) -> Result<String, String> {
    let whole = Path::new(program).is_absolute();
    whole.then(|| program.into()).ok_or("not looked for".into())
}

pub(crate) fn ready(_: &RemoteMcp, _: &[PathBuf]) -> Result<(), String> {
    Err("a server that is a program needs a Unix system".into())
}

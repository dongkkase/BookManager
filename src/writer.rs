//! Native EPUB authoring. A .bmepub project, its working copy and the reader's
//! published EPUB are separate documents. Opening one never writes to another.
use anyhow::{Context,Result,bail,ensure};
use serde::{Deserialize,Serialize};
use serde_json::{Value,json};
use std::{
    collections::{HashMap,HashSet},
    path::{Path,PathBuf},
    sync::{Arc,LazyLock},
};
use uuid::Uuid;

mod model;
pub(crate) mod plain;
pub(crate) mod blank;
pub(crate) mod search;
pub(crate) mod incoming;
mod flow;
pub(crate) mod blocks;
pub(crate) mod selection;
pub(crate) mod table;
pub(crate) mod elements;
pub(crate) mod presets;
pub(crate) mod illustration;
mod structure;
pub(crate) mod history;
mod validation;
pub(crate) use validation::link as valid_link;
mod media;
pub(crate) use media::video;
pub(crate) mod soundtrack;
pub(crate) mod tts;
pub(crate) mod css;
pub(crate) mod output;
pub(crate) mod wheel;
mod package;
mod recovery;
#[cfg(test)]
mod tests;

pub(crate) use model::*;
pub(crate) use flow::{Flow,Insertion,Position};
pub(crate) use recovery::{Origin,Record,Recovery,Store};
pub(crate) use package::Target;
const DOCUMENT:usize=384<<20;
const ASSETS:usize=128<<20;
const SINGLE:usize=20<<20;
pub(crate) const CHAPTERS:usize=2000;
const MAX_NODES:usize=3_000_000;

fn check(stop:&impl Fn()->bool)->Result<()> {
    ensure!(!stop(),"작업을 중단했습니다.");
    Ok(())
}

pub(crate) fn uid(prefix:&str)->String {format!("{prefix}_{}",Uuid::new_v4())}

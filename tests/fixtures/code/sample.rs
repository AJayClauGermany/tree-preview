//! Crate docs.
use std::collections::HashMap;

pub const LIMIT: usize = 10;
static NAME: &str = "x";

/// A cache.
#[derive(Debug)]
pub struct Cache<K, V>
where
    K: Eq,
{
    /// The entries.
    pub entries: HashMap<K, V>,
    hits: u64,
}

pub struct Id(pub u32);

pub enum Event {
    Start,
    Stop { code: i32 },
}

pub trait Store {
    type Item;
    fn get(&self, key: &str) -> Option<Self::Item>;
    fn len(&self) -> usize {
        0
    }
}

impl<K: Eq, V> Cache<K, V> {
    pub fn new() -> Self {
        fn hidden() {}
        hidden();
        todo!()
    }

    pub async fn fetch(
        &self,
        key: K, // the key
        retries: u32,
    ) -> Result<V, String> {
        Err(key_error().unwrap())
    }
}

type Alias = Vec<u8>;

macro_rules! shout {
    ($x:expr) => {
        println!("{}", $x)
    };
}

fn key_error() -> Option<String> {
    None
}

mod nested {
    pub fn inner() {}
}

extern "C" {
    fn abs(x: i32) -> i32;
}

//! Cache plafonné en octets ; l'élément le moins récemment utilisé part le premier.

use std::collections::HashMap;
use std::hash::Hash;

pub struct LruCache<K, V> {
    items: HashMap<K, (V, usize, u64)>,
    used: usize,
    limit: usize,
    clock: u64,
}

impl<K: Eq + Hash + Clone, V> LruCache<K, V> {
    pub fn new(limit: usize) -> Self {
        Self {
            items: HashMap::new(),
            used: 0,
            limit,
            clock: 0,
        }
    }

    pub fn used(&self) -> usize {
        self.used
    }

    pub fn get(&mut self, key: &K) -> Option<&V> {
        self.clock += 1;
        let entry = self.items.get_mut(key)?;
        entry.2 = self.clock;
        Some(&entry.0)
    }

    /// Range une valeur pesant `bytes`. Renvoie `false` si elle dépasse à elle seule le plafond.
    pub fn insert(&mut self, key: K, value: V, bytes: usize) -> bool {
        self.remove(&key);
        if bytes > self.limit {
            return false;
        }
        while self.used + bytes > self.limit {
            let Some(oldest) = self
                .items
                .iter()
                .min_by_key(|(_, e)| e.2)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            self.remove(&oldest);
        }
        self.clock += 1;
        self.used += bytes;
        self.items.insert(key, (value, bytes, self.clock));
        true
    }

    pub fn remove(&mut self, key: &K) -> Option<V> {
        let (value, bytes, _) = self.items.remove(key)?;
        self.used -= bytes;
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plafond_et_eviction() {
        let mut c = LruCache::new(100);
        assert!(c.insert("a", 1, 40) && c.insert("b", 2, 40));
        assert_eq!(c.get(&"a"), Some(&1));
        assert!(c.insert("c", 3, 40));
        assert_eq!(c.get(&"b"), None);
        assert_eq!(c.get(&"a"), Some(&1));
        assert_eq!(c.used(), 80);
        assert!(!c.insert("d", 4, 101));
        assert!(c.insert("a", 5, 10));
        assert_eq!(c.used(), 50);
    }
}

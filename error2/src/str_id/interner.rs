use std::sync::Arc;

use append_only_vec::AppendOnlyVec;
use scc::HashIndex;

use super::{StrId, small_string::SmallString};

#[derive(Debug, Default)]
pub(super) struct Interner {
    vec: AppendOnlyVec<SmallString>,
    map: HashIndex<SmallString, StrId>,
}

impl Interner {
    // Different keys can lock different buckets. Only push knows the slot it
    // reserved; sampling len before the append may give two files the same ID.
    fn intern(&self, name: SmallString) -> StrId {
        *self
            .map
            .entry_sync(name.clone())
            .or_insert_with(|| StrId::new(self.vec.push(name)))
    }

    pub(super) fn intern_static(&self, s: &'static str) -> StrId {
        self.intern(SmallString::Borrowed(s))
    }

    #[allow(dead_code)]
    pub(super) fn intern_normal(&self, s: &str) -> StrId {
        if let Some(id) = self.map.get_sync(s) {
            return *id.get();
        }
        self.intern(SmallString::Owned(Arc::from(s)))
    }

    #[inline]
    pub(super) fn lookup(&self, id: &StrId) -> &str {
        self.vec[id.inner()].as_str()
    }
}

#[cfg(test)]
mod tests {
    use super::Interner;
    use std::{sync::Barrier, thread};

    #[test]
    fn concurrent_inserts_keep_distinct_files_and_deduplicate_shared_names() {
        let interner = Interner::default();
        let names = [
            "a.rs", "b.rs", "c.rs", "d.rs", "e.rs", "f.rs", "g.rs", "h.rs", "i.rs", "j.rs", "k.rs",
            "l.rs", "m.rs", "n.rs", "o.rs", "p.rs",
        ];
        let gate = Barrier::new(names.len());
        thread::scope(|scope| {
            for name in names {
                let table = &interner;
                let gate = &gate;
                scope.spawn(move || {
                    gate.wait();
                    let id = table.intern_static(name);
                    assert_eq!(table.lookup(&id), name);
                    assert_eq!(table.intern_normal(name).inner(), id.inner());
                    for index in 0..128 {
                        let shared = format!("common/{index}.rs");
                        let unique = format!("{name}/{index}.rs");
                        for file in [&shared, &unique] {
                            let id = table.intern_normal(file);
                            assert_eq!(table.lookup(&id), file);
                            assert_eq!(table.intern_normal(file).inner(), id.inner());
                        }
                    }
                });
            }
        });
        assert_eq!(interner.vec.len(), interner.map.len());
    }
}

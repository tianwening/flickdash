//! In-memory page leases for the file search command.
//!
//! A lease pins one immutable index snapshot, the sorted slots of the complete
//! filtered result, and the query conditions that produced them. The first
//! page computes the slots; later pages validate the cursor and slice the
//! saved ids, so they never re-run the matcher.

use std::sync::Arc;
use std::time::{Duration, Instant};

use flickdash_core::files::FileIndex;
use flickdash_core::fuzzy::Sensitivity;

pub(crate) const DEFAULT_PAGE_LIMIT: usize = 100;
pub(crate) const MAX_PAGE_LIMIT: usize = 200;
pub(crate) const MAX_ACTIVE_LEASES: usize = 2;
pub(crate) const LEASE_TTL: Duration = Duration::from_secs(30);

const CURSOR_VERSION: &str = "v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PageScope {
    Files,
    HomeAll,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PageSpec {
    pub query: String,
    pub sensitivity: Sensitivity,
    pub scope: PageScope,
    pub filter_key: String,
}

struct Lease {
    id: u64,
    index: Arc<FileIndex>,
    revision: u64,
    spec: PageSpec,
    slots: Vec<u32>,
    last_used: Instant,
}

pub(crate) struct PagePlan {
    pub index: Arc<FileIndex>,
    pub slots: Vec<u32>,
    pub total: usize,
    pub next_cursor: Option<String>,
    pub revision: u64,
}

pub(crate) enum PageLookup {
    Page(PagePlan),
    Stale { revision: u64 },
}

pub(crate) struct FilePageRegistry {
    leases: Vec<Lease>,
    next_id: u64,
}

impl Default for FilePageRegistry {
    fn default() -> Self {
        Self {
            leases: Vec::new(),
            next_id: 1,
        }
    }
}

impl FilePageRegistry {
    pub(crate) fn expire(&mut self, now: Instant) {
        self.leases
            .retain(|lease| now.saturating_duration_since(lease.last_used) < LEASE_TTL);
    }

    pub(crate) fn clear(&mut self) {
        self.leases.clear();
    }

    fn make_room(&mut self) {
        while self.leases.len() >= MAX_ACTIVE_LEASES {
            let Some((oldest, _)) = self
                .leases
                .iter()
                .enumerate()
                .min_by_key(|(_, lease)| lease.last_used)
            else {
                break;
            };
            self.leases.remove(oldest);
        }
    }

    pub(crate) fn first_page(
        &mut self,
        spec: PageSpec,
        index: Arc<FileIndex>,
        revision: u64,
        slots: Vec<u32>,
        limit: usize,
        now: Instant,
    ) -> PageLookup {
        self.expire(now);
        let limit = limit.max(1);
        let total = slots.len();
        let end = total.min(limit);
        let page_slots = slots[..end].to_vec();
        let next_cursor = if end < total {
            self.make_room();
            let id = self.next_id;
            self.next_id += 1;
            let cursor = encode_cursor(id, end);
            self.leases.push(Lease {
                id,
                index: Arc::clone(&index),
                revision,
                spec,
                slots,
                last_used: now,
            });
            Some(cursor)
        } else {
            None
        };
        PageLookup::Page(PagePlan {
            index,
            slots: page_slots,
            total,
            next_cursor,
            revision,
        })
    }

    pub(crate) fn continue_page(
        &mut self,
        cursor: &str,
        spec: &PageSpec,
        current_revision: u64,
        limit: usize,
        now: Instant,
    ) -> PageLookup {
        self.expire(now);
        let stale = PageLookup::Stale {
            revision: current_revision,
        };
        let Some((id, offset)) = decode_cursor(cursor) else {
            return stale;
        };
        let Some(lease) = self.leases.iter_mut().find(|lease| lease.id == id) else {
            return stale;
        };
        if lease.spec != *spec {
            return stale;
        }
        let total = lease.slots.len();
        let limit = limit.max(1);
        let start = offset.min(total);
        let end = total.min(start.saturating_add(limit));
        let page_slots = lease.slots[start..end].to_vec();
        let next_cursor = if end < total {
            Some(encode_cursor(lease.id, end))
        } else {
            None
        };
        lease.last_used = now;
        let index = Arc::clone(&lease.index);
        let revision = lease.revision;
        PageLookup::Page(PagePlan {
            index,
            slots: page_slots,
            total,
            next_cursor,
            revision,
        })
    }

    #[cfg(test)]
    fn active_leases(&self) -> usize {
        self.leases.len()
    }
}

fn encode_cursor(lease_id: u64, offset: usize) -> String {
    format!("{CURSOR_VERSION}.{lease_id}.{offset}")
}

fn decode_cursor(cursor: &str) -> Option<(u64, usize)> {
    let mut parts = cursor.split('.');
    if parts.next()? != CURSOR_VERSION {
        return None;
    }
    let id_text = parts.next()?;
    let offset_text = parts.next()?;
    if parts.next().is_some() || !is_decimal(id_text) || !is_decimal(offset_text) {
        return None;
    }
    let id = id_text.parse::<u64>().ok()?;
    let offset = offset_text.parse::<usize>().ok()?;
    if id == 0 {
        return None;
    }
    Some((id, offset))
}

fn is_decimal(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use flickdash_core::files::FileEntry;

    fn empty_index() -> FileIndex {
        FileIndex::new(Vec::<FileEntry>::new())
    }

    fn spec(query: &str) -> PageSpec {
        PageSpec {
            query: query.into(),
            sensitivity: Sensitivity::Medium,
            scope: PageScope::Files,
            filter_key: "all".into(),
        }
    }

    fn slots(count: usize) -> Vec<u32> {
        (0..count as u32).collect()
    }

    fn page(lookup: PageLookup) -> PagePlan {
        match lookup {
            PageLookup::Page(plan) => plan,
            PageLookup::Stale { .. } => panic!("expected a page, got stale"),
        }
    }

    #[test]
    fn pages_traverse_the_complete_slot_order_once() {
        let index = Arc::new(empty_index());
        let mut registry = FilePageRegistry::default();
        let now = Instant::now();
        let first =
            page(registry.first_page(spec(""), Arc::clone(&index), 7, slots(250), 100, now));
        assert_eq!(first.slots, slots(100));
        assert_eq!(first.total, 250);
        assert_eq!(first.revision, 7);
        assert!(first.next_cursor.is_some());

        let cursor = first.next_cursor.clone().unwrap();
        let second =
            page(registry.continue_page(&cursor, &spec(""), 99, 100, now + Duration::from_secs(1)));
        assert_eq!(second.slots, (100..200).collect::<Vec<u32>>());
        assert_eq!(second.revision, 7);
        assert!(second.next_cursor.is_some());

        let cursor = second.next_cursor.clone().unwrap();
        let third =
            page(registry.continue_page(&cursor, &spec(""), 99, 100, now + Duration::from_secs(2)));
        assert_eq!(third.slots, (200..250).collect::<Vec<u32>>());
        assert_eq!(third.total, 250);
        assert_eq!(third.next_cursor, None);
    }

    #[test]
    fn results_that_fit_on_one_page_do_not_create_a_lease() {
        let index = Arc::new(empty_index());
        let mut registry = FilePageRegistry::default();
        let now = Instant::now();
        let first =
            page(registry.first_page(spec("x"), Arc::clone(&index), 1, slots(10), 100, now));
        assert_eq!(first.slots.len(), 10);
        assert_eq!(first.next_cursor, None);
        assert_eq!(registry.active_leases(), 0);
        assert!(matches!(
            registry.continue_page("v1.1.10", &spec("x"), 1, 100, now),
            PageLookup::Stale { revision: 1 }
        ));
    }

    #[test]
    fn malformed_and_mismatched_cursors_are_stale() {
        let index = Arc::new(empty_index());
        let mut registry = FilePageRegistry::default();
        let now = Instant::now();
        let first =
            page(registry.first_page(spec("report"), Arc::clone(&index), 5, slots(10), 2, now));
        let cursor = first.next_cursor.clone().unwrap();
        for bad in [
            "", "v1", "v1.1", "v1.1.2.3", "v1.0.2", "v1.+1.2", "v1.1.-2", "v2.1.2", "v1.a.2",
        ] {
            assert!(
                matches!(
                    registry.continue_page(bad, &spec("report"), 5, 2, now),
                    PageLookup::Stale { .. }
                ),
                "cursor {bad:?}"
            );
        }
        let mut other = spec("report");
        other.query = "other".into();
        assert!(matches!(
            registry.continue_page(&cursor, &other, 5, 2, now),
            PageLookup::Stale { revision: 5 }
        ));
        let mut other = spec("report");
        other.filter_key = "extensions:pdf".into();
        assert!(matches!(
            registry.continue_page(&cursor, &other, 5, 2, now),
            PageLookup::Stale { revision: 5 }
        ));
        let mut other = spec("report");
        other.scope = PageScope::HomeAll;
        assert!(matches!(
            registry.continue_page(&cursor, &other, 5, 2, now),
            PageLookup::Stale { revision: 5 }
        ));
        let mut other = spec("report");
        other.sensitivity = Sensitivity::High;
        assert!(matches!(
            registry.continue_page(&cursor, &other, 5, 2, now),
            PageLookup::Stale { revision: 5 }
        ));
    }

    #[test]
    fn expired_and_least_recently_used_leases_are_released() {
        let index = Arc::new(empty_index());
        let mut registry = FilePageRegistry::default();
        let now = Instant::now();
        let first = page(registry.first_page(spec("a"), Arc::clone(&index), 1, slots(10), 2, now));
        let cursor_a = first.next_cursor.clone().unwrap();
        let second = page(registry.first_page(
            spec("b"),
            Arc::clone(&index),
            1,
            slots(10),
            2,
            now + Duration::from_secs(1),
        ));
        let cursor_b = second.next_cursor.clone().unwrap();
        // Touch A so B becomes the least recently used lease.
        assert!(matches!(
            registry.continue_page(&cursor_a, &spec("a"), 1, 2, now + Duration::from_secs(2)),
            PageLookup::Page(_)
        ));
        let _ = page(registry.first_page(
            spec("c"),
            Arc::clone(&index),
            1,
            slots(10),
            2,
            now + Duration::from_secs(3),
        ));
        assert!(matches!(
            registry.continue_page(&cursor_b, &spec("b"), 1, 2, now + Duration::from_secs(3)),
            PageLookup::Stale { .. }
        ));
        assert!(matches!(
            registry.continue_page(&cursor_a, &spec("a"), 1, 2, now + Duration::from_secs(3)),
            PageLookup::Page(_)
        ));
        assert_eq!(registry.active_leases(), 2);
        assert!(matches!(
            registry.continue_page(
                &cursor_a,
                &spec("a"),
                1,
                2,
                now + Duration::from_secs(3) + LEASE_TTL
            ),
            PageLookup::Stale { .. }
        ));
        assert_eq!(registry.active_leases(), 0);
    }

    #[test]
    fn dropping_or_expiring_a_lease_releases_the_snapshot() {
        let index = Arc::new(empty_index());
        let mut registry = FilePageRegistry::default();
        let now = Instant::now();
        let first = page(registry.first_page(spec("a"), Arc::clone(&index), 1, slots(10), 2, now));
        assert_eq!(Arc::strong_count(&index), 3);
        drop(first);
        let _ = registry.active_leases();
        let _ = registry.continue_page("v1.999.2", &spec("a"), 1, 2, now + LEASE_TTL);
        assert_eq!(Arc::strong_count(&index), 1);
    }
}

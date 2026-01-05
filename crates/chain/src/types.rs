//! Log filter and block identifier types for RPC queries.

use alloy::primitives::{Address, B256};

/// Block identifier for queries.
#[derive(Debug, Clone, Copy)]
pub enum BlockId {
    /// Latest mined block.
    Latest,
    /// Pending block (not yet mined).
    Pending,
    /// Earliest/genesis block.
    Earliest,
    /// Block by number.
    Number(u64),
    /// Block by hash.
    Hash(B256),
}

/// Filter for fetching logs from the blockchain.
#[derive(Debug, Clone, Default)]
pub struct LogFilter {
    /// Starting block number.
    pub from_block: Option<u64>,
    /// Ending block number.
    pub to_block: Option<u64>,
    /// Contract address to filter by.
    pub address: Option<Address>,
    /// Topic filters (topic0, topic1, topic2, topic3).
    pub topics: Vec<Option<B256>>,
}

impl LogFilter {
    /// Create a new empty log filter.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the starting block number.
    pub fn from_block(mut self, block: u64) -> Self {
        self.from_block = Some(block);
        self
    }

    /// Set the ending block number.
    pub fn to_block(mut self, block: u64) -> Self {
        self.to_block = Some(block);
        self
    }

    /// Set the contract address to filter by.
    pub fn address(mut self, addr: Address) -> Self {
        self.address = Some(addr);
        self
    }

    /// Set topic0 (event signature).
    pub fn topic0(mut self, topic: B256) -> Self {
        if self.topics.is_empty() {
            self.topics.push(Some(topic));
        } else {
            self.topics[0] = Some(topic);
        }
        self
    }

    /// Set topic1.
    pub fn topic1(mut self, topic: B256) -> Self {
        while self.topics.len() < 1 {
            self.topics.push(None);
        }
        if self.topics.len() == 1 {
            self.topics.push(Some(topic));
        } else {
            self.topics[1] = Some(topic);
        }
        self
    }

    /// Set topic2.
    pub fn topic2(mut self, topic: B256) -> Self {
        while self.topics.len() < 2 {
            self.topics.push(None);
        }
        if self.topics.len() == 2 {
            self.topics.push(Some(topic));
        } else {
            self.topics[2] = Some(topic);
        }
        self
    }

    /// Set topic3.
    pub fn topic3(mut self, topic: B256) -> Self {
        while self.topics.len() < 3 {
            self.topics.push(None);
        }
        if self.topics.len() == 3 {
            self.topics.push(Some(topic));
        } else {
            self.topics[3] = Some(topic);
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_log_filter_default() {
        let filter = LogFilter::default();
        assert!(filter.from_block.is_none());
        assert!(filter.to_block.is_none());
        assert!(filter.address.is_none());
        assert!(filter.topics.is_empty());
    }

    #[test]
    fn test_log_filter_new() {
        let filter = LogFilter::new();
        assert!(filter.from_block.is_none());
        assert!(filter.to_block.is_none());
        assert!(filter.address.is_none());
        assert!(filter.topics.is_empty());
    }

    #[test]
    fn test_log_filter_builder() {
        let filter = LogFilter::new()
            .from_block(1000)
            .to_block(2000)
            .address(Address::ZERO)
            .topic0(B256::ZERO);

        assert_eq!(filter.from_block, Some(1000));
        assert_eq!(filter.to_block, Some(2000));
        assert!(filter.address.is_some());
        assert_eq!(filter.topics.len(), 1);
    }

    #[test]
    fn test_log_filter_clone() {
        let filter = LogFilter::new().from_block(100);
        let cloned = filter.clone();
        assert_eq!(filter.from_block, cloned.from_block);
    }

    #[test]
    fn test_log_filter_multiple_topics() {
        let filter = LogFilter::new()
            .topic0(B256::ZERO)
            .topic1(B256::ZERO)
            .topic2(B256::ZERO);

        assert_eq!(filter.topics.len(), 3);
    }

    #[test]
    fn test_log_filter_topic1_without_topic0() {
        let filter = LogFilter::new().topic1(B256::ZERO);

        // Should have None for topic0 and Some for topic1
        assert_eq!(filter.topics.len(), 2);
        assert!(filter.topics[0].is_none());
        assert!(filter.topics[1].is_some());
    }

    #[test]
    fn test_block_id_variants() {
        let latest = BlockId::Latest;
        let pending = BlockId::Pending;
        let earliest = BlockId::Earliest;
        let number = BlockId::Number(12345);
        let hash = BlockId::Hash(B256::ZERO);

        assert!(matches!(latest, BlockId::Latest));
        assert!(matches!(pending, BlockId::Pending));
        assert!(matches!(earliest, BlockId::Earliest));
        assert!(matches!(number, BlockId::Number(12345)));
        assert!(matches!(hash, BlockId::Hash(_)));
    }

    #[test]
    fn test_block_id_copy() {
        let block = BlockId::Number(100);
        let copied = block;
        assert!(matches!(copied, BlockId::Number(100)));
    }

    #[test]
    fn test_block_id_debug() {
        let block = BlockId::Latest;
        let debug = format!("{:?}", block);
        assert!(debug.contains("Latest"));
    }

    #[test]
    fn test_log_filter_debug() {
        let filter = LogFilter::new().from_block(100);
        let debug = format!("{:?}", filter);
        assert!(debug.contains("100"));
    }

    #[test]
    fn test_log_filter_chain_all() {
        let filter = LogFilter::new()
            .from_block(1000)
            .to_block(2000)
            .address(Address::ZERO)
            .topic0(B256::ZERO)
            .topic1(B256::ZERO)
            .topic2(B256::ZERO)
            .topic3(B256::ZERO);

        assert_eq!(filter.from_block, Some(1000));
        assert_eq!(filter.to_block, Some(2000));
        assert!(filter.address.is_some());
        assert_eq!(filter.topics.len(), 4);
    }
}

//! Token identification.

/// A unique token identifier, encoded as a 20-byte Ethereum address.
///
/// # Examples
///
/// ```
/// use swaproute_domain::TokenId;
///
/// let id = TokenId::new([0xaa; 20]);
/// assert_eq!(id.as_bytes(), &[0xaa; 20]);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TokenId([u8; 20]);

impl TokenId {
    /// Creates a new token identifier from raw address bytes.
    #[must_use]
    pub fn new(bytes: [u8; 20]) -> Self {
        Self(bytes)
    }

    /// Returns the raw bytes of this token identifier.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8; 20] {
        &self.0
    }
}

impl core::fmt::Display for TokenId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "0x")?;
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

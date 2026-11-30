/// Adds two numbers, or `None` on overflow.
///
/// ```
/// assert_eq!(fixture::add(1, 2), Some(3));
/// ```
#[must_use]
pub fn add(a: u32, b: u32) -> Option<u32> {
    a.checked_add(b)
}

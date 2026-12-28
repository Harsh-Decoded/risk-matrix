//! What users see as the product's name. It comes from the `brand` folder and stands nowhere else, so that a new name
//! changes that folder only.

pub const NAME: &str = include_str!("../../../brand/name.txt").trim_ascii();

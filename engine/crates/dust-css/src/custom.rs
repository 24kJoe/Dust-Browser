//! Custom properties: the names that begin with `--`, and their values.

use std::rc::Rc;

use crate::Token;
use crate::fast::FastMap;

/// All custom properties of an element. Pages can have thousands, and most elements add none or
/// a few; so each only notes what differs from the element around it.
#[derive(Clone, Default, Debug)]
pub struct Custom(Rc<Layer>);

/// None is for those that are unset here, whatever they are further up.
pub(crate) type Own = FastMap<Rc<str>, Option<Rc<[Token]>>>;

#[derive(Default, Debug)]
struct Layer {
    own: Own,
    above: Option<Custom>,
}

impl Custom {
    pub fn get(&self, name: &str) -> Option<&[Token]> {
        let mut at = self;
        loop {
            if let Some(value) = at.0.own.get(name) {
                return value.as_deref();
            }
            at = at.0.above.as_ref()?;
        }
    }

    /// These with others on top.
    pub(crate) fn with(&self, mut own: Own) -> Self {
        // Each layer is larger than those on top of it, so there are never many to look through.
        let mut above = Some(self);
        while let Some(layer) = above.filter(|l| l.0.own.len() <= own.len()) {
            for (name, value) in &layer.0.own {
                if !own.contains_key(name) {
                    own.insert(name.clone(), value.clone());
                }
            }
            above = layer.0.above.as_ref();
        }
        Self(Rc::new(Layer { own, above: above.cloned() }))
    }
}

/// Those with the same values in different layers count as different, which happens only when
/// they came about in different ways.
impl PartialEq for Custom {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0) || (self.0.own == other.0.own && self.0.above == other.0.above)
    }
}

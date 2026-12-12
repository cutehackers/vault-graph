use std::cell::RefCell;
use std::rc::Rc;

use anyhow::Context as _;
use vg_verify::AstGrepReader;

thread_local! {
    static READER: RefCell<Option<Rc<AstGrepReader>>> = const { RefCell::new(None) };
}

pub(crate) fn load_code_reader() -> anyhow::Result<Rc<AstGrepReader>> {
    READER.with(|slot| {
        if let Some(reader) = slot.borrow().as_ref() {
            return Ok(Rc::clone(reader));
        }
        let reader = Rc::new(AstGrepReader::load().context("cannot load the code readers")?);
        *slot.borrow_mut() = Some(Rc::clone(&reader));
        Ok(reader)
    })
}

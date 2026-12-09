use std::cell::Cell;

use vg_store::Store;

use crate::pipeline::hash_content;
use crate::{BuildError, ChatModel};

pub struct SavedAnswers<'a> {
    pub chat: &'a dyn ChatModel,
    pub store: &'a Store,
    pub model: &'a str,
    pub is_asking_again: bool,
    reused: Cell<usize>,
}

impl<'a> SavedAnswers<'a> {
    #[must_use]
    pub fn make(
        chat: &'a dyn ChatModel,
        store: &'a Store,
        model: &'a str,
        is_asking_again: bool,
    ) -> Self {
        Self {
            chat,
            store,
            model,
            is_asking_again,
            reused: Cell::new(0),
        }
    }

    #[must_use]
    pub fn count_reused(&self) -> usize {
        self.reused.get()
    }

    fn name_file(&self, system: &str, user: &str, schema: &serde_json::Value) -> String {
        let asked = [self.model, system, user, &schema.to_string()].join("\u{0}");
        format!("answers/{}.json", hash_content(&asked))
    }
}

impl ChatModel for SavedAnswers<'_> {
    fn complete_json(
        &self,
        system: &str,
        user: &str,
        schema: &serde_json::Value,
    ) -> Result<String, BuildError> {
        let file = self.name_file(system, user, schema);
        if !self.is_asking_again
            && let Ok(Some(saved)) = self.store.read_cache(&file)
            && serde_json::from_str::<serde_json::Value>(&saved).is_ok()
        {
            self.reused.set(self.reused.get() + 1);
            return Ok(saved);
        }
        let answer = self.chat.complete_json(system, user, schema)?;
        if serde_json::from_str::<serde_json::Value>(&answer).is_ok() {
            self.store.write_cache(&file, &answer)?;
        }
        Ok(answer)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    struct CountingChat {
        answers: RefCell<Vec<&'static str>>,
        asked: Cell<usize>,
    }

    impl ChatModel for CountingChat {
        fn complete_json(
            &self,
            _: &str,
            _: &str,
            _: &serde_json::Value,
        ) -> Result<String, BuildError> {
            self.asked.set(self.asked.get() + 1);
            Ok(self.answers.borrow_mut().remove(0).to_owned())
        }
    }

    fn make_store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path());
        store.init(vg_store::Sharing::Team).unwrap();
        (dir, store)
    }

    #[test]
    fn the_same_question_to_the_same_model_is_asked_once() {
        let (_dir, store) = make_store();
        let chat = CountingChat {
            answers: RefCell::new(vec![r#"{"a":1}"#, r#"{"a":2}"#, r#"{"a":3}"#, r#"{"a":4}"#]),
            asked: Cell::new(0),
        };
        let schema = serde_json::json!({"type": "object"});
        let saved = SavedAnswers::make(&chat, &store, "model-a", false);

        assert_eq!(
            saved.complete_json("s", "text", &schema).unwrap(),
            r#"{"a":1}"#
        );
        assert_eq!(
            saved.complete_json("s", "text", &schema).unwrap(),
            r#"{"a":1}"#
        );
        assert_eq!(saved.count_reused(), 1);
        assert_eq!(
            saved.complete_json("s", "other text", &schema).unwrap(),
            r#"{"a":2}"#
        );

        let other_model = SavedAnswers::make(&chat, &store, "model-b", false);
        assert_eq!(
            other_model.complete_json("s", "text", &schema).unwrap(),
            r#"{"a":3}"#
        );

        let again = SavedAnswers::make(&chat, &store, "model-a", true);
        assert_eq!(
            again.complete_json("s", "text", &schema).unwrap(),
            r#"{"a":4}"#
        );
        assert_eq!(chat.asked.get(), 4);
        assert_eq!(
            saved.complete_json("s", "text", &schema).unwrap(),
            r#"{"a":4}"#
        );
    }

    #[test]
    fn an_answer_that_is_not_json_is_not_kept() {
        let (_dir, store) = make_store();
        let chat = CountingChat {
            answers: RefCell::new(vec!["{broken", r#"{"a":1}"#]),
            asked: Cell::new(0),
        };
        let schema = serde_json::json!({"type": "object"});
        let saved = SavedAnswers::make(&chat, &store, "model-a", false);

        assert_eq!(
            saved.complete_json("s", "text", &schema).unwrap(),
            "{broken"
        );
        assert_eq!(
            saved.complete_json("s", "text", &schema).unwrap(),
            r#"{"a":1}"#
        );
        assert_eq!(chat.asked.get(), 2);
    }
}

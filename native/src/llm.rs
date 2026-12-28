//! Model handles are immutable and can be shared by independent callers.
use super::{Str, call, get, optional, owned, release, string, text};
use silantui::{Llm, ModelOptions};

#[unsafe(no_mangle)]
extern "C" fn silantui_llm_load(profile: Str, model: Str) -> *mut Llm {
    owned(|| {
        let options = ModelOptions {
            model: optional(model)?.map(str::to_owned),
            ..Default::default()
        };
        Ok(Llm::load(optional(profile)?, options)?)
    })
}

#[unsafe(no_mangle)]
extern "C" fn silantui_llm_submit(handle: Option<&Llm>, prompt: Str, model: Str) -> Str {
    string(|| {
        let llm = get(handle)?;
        let prompt = text(prompt)?;
        Ok(match optional(model)? {
            Some(name) => llm.with_model(name)?.submit(prompt)?,
            None => llm.submit(prompt)?,
        })
    })
}

release!(silantui_llm_free, Llm);

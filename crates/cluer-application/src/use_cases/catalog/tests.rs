use cluer_domain::{
    model::AudioChannel,
    ports::{LlmRequest, ProviderKind},
};
use futures::executor::block_on;

use super::{fakes::*, *};

fn providers<P: ?Sized>(wrap: fn(FakeProvider) -> Arc<P>) -> Vec<Arc<P>> {
    vec![
        wrap(FakeProvider::new("cloud", ProviderKind::Cloud, true)),
        wrap(FakeProvider::new("local", ProviderKind::Local, true)),
        wrap(FakeProvider::new("soon", ProviderKind::Cloud, false)),
        wrap(FakeProvider::new("cloud2", ProviderKind::Cloud, true)),
    ]
}

fn stt() -> SttCatalog {
    SttCatalog::new(providers(|p| Arc::new(p) as Arc<dyn SttProvider>), Arc::new(MemSecrets::default()))
}

fn llm() -> LlmCatalog {
    LlmCatalog::new(providers(|p| Arc::new(p) as Arc<dyn LlmProvider>), Arc::new(MemSecrets::default()))
}

fn settings(p: &str) -> SttSettings {
    SttSettings { provider: p.into(), ..SttSettings::default() }
}

#[test]
fn key_lifecycle_is_trimmed_and_named_per_family() {
    let c = stt();
    assert!(!c.has_api_key("cloud").unwrap());
    c.save_api_key("cloud", &Secret::new("  sk-1 \n")).unwrap();
    assert!(c.has_api_key("cloud").unwrap());
    assert_eq!(api_key_name("stt", "cloud"), "stt.cloud.api_key");
    c.delete_api_key("cloud").unwrap();
    assert!(!c.has_api_key("cloud").unwrap());
}

#[test]
fn rejects_bad_key_operations() {
    let c = stt();
    assert!(matches!(c.save_api_key("cloud", &Secret::new(" ")), Err(SetupError::EmptyApiKey)));
    assert!(matches!(c.save_api_key("local", &Secret::new("x")), Err(SetupError::NoKeyNeeded(_))));
    assert!(matches!(c.delete_api_key("nope"), Err(SetupError::UnknownProvider(_))));
    assert_eq!(c.list().len(), 4);
}

#[test]
fn stt_build_requires_key_only_for_cloud() {
    let c = stt();
    assert!(matches!(c.build(&settings("cloud")), Err(SetupError::MissingApiKey(_))));
    c.save_api_key("cloud", &Secret::new("sk-1")).unwrap();
    assert_eq!(c.build(&settings("cloud")).unwrap().provider_id(), "fake+key");
    let local = c.build(&settings("local")).unwrap();
    assert_eq!(local.provider_id(), "fake");
    assert!(block_on(local.open(AudioChannel::Me, 16_000)).is_err());
    assert!(matches!(c.build(&settings("soon")), Err(SetupError::NotAvailable(_))));
    assert!(matches!(c.build(&settings("x")), Err(SetupError::UnknownProvider(_))));
    assert!(SetupError::EmptyApiKey.to_string().contains("vacía"));
    assert_eq!(c.default_model("cloud").unwrap(), "stt-falso");
}

#[test]
fn llm_picks_first_configured_provider_and_default_model() {
    let c = llm();
    assert!(matches!(c.build(&LlmSettings::default()), Err(SetupError::NothingConfigured)));
    c.save_api_key("cloud2", &Secret::new("sk-1")).unwrap();
    let client = c.build(&LlmSettings::default()).unwrap();
    assert_eq!(client.backend_name(), "fake+key");
    assert_eq!(client.model(), "modelo-por-defecto");
    assert!(
        block_on(client.stream(LlmRequest {
            history: vec![],
            system: String::new(),
            user: String::new(),
            images: vec![],
            max_tokens: 1
        }))
        .is_err()
    );

    // Las claves de una familia no sirven para la otra.
    assert!(!stt().has_api_key("cloud2").unwrap());

    let chosen = LlmSettings { provider: Some("local".into()), model: Some("m2".into()) };
    assert_eq!(c.build(&chosen).unwrap().model(), "m2");
    assert_eq!(c.default_model("cloud").unwrap(), "modelo-por-defecto");
    assert!(c.default_model("x").is_err());
}

#[test]
fn models_and_account_need_the_key_then_ask_the_provider() {
    let c = llm();
    assert!(matches!(block_on(c.models("cloud2")), Err(SetupError::MissingApiKey(_))));
    c.save_api_key("cloud2", &Secret::new("sk-1")).unwrap();
    let copy = c.clone();
    // El proveedor falso no publica modelos ni saldo: llega el error del adaptador.
    assert!(matches!(
        block_on(copy.models("cloud2")),
        Err(SetupError::Adapter(AdapterError::Unsupported(_)))
    ));
    assert!(matches!(
        block_on(copy.account("cloud2")),
        Err(SetupError::Adapter(AdapterError::Unsupported(_)))
    ));
    assert!(matches!(block_on(c.account("x")), Err(SetupError::UnknownProvider(_))));
}

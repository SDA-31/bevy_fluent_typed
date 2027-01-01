use super::{BindingFailed, BindingFailure, BindingStatus, OwnedStatus};
use crate::{
	FormatError, Localized, ModuleFailure, ModuleFailureStage, ModuleLoadError,
	bevy::prelude::{Text, TextSpan, World},
	binding_summary,
	fluent_typed::{L10nError, MessageContract},
	tests::TestCatalog,
};
use std::{any::TypeId, error::Error, fmt, ptr, sync::Arc};

type Failure = BindingFailure<&'static str>;

fn missing(locale: &'static str, key: &str) -> Failure {
	Failure::Message {
		locale,
		error: L10nError::MessageNotFound { id: key.to_owned() }.into(),
	}
}

fn failed() -> OwnedStatus<&'static str> {
	OwnedStatus::Failed {
		failures: Arc::from([missing("es", "play"), missing("de", "play")]),
	}
}

#[test]
fn failed_attempts_keep_locale_order_and_identity() {
	let a = failed();
	let b = a.clone();
	assert_eq!(a, b);
	assert_eq!(a, failed());

	let reverse = OwnedStatus::Failed {
		failures: Arc::from([missing("de", "play"), missing("es", "play")]),
	};
	assert_ne!(a, reverse);
	assert_ne!(
		a,
		OwnedStatus::Failed {
			failures: Arc::from([missing("es", "play")])
		}
	);

	let failure = || ModuleFailure::new(ModuleFailureStage::Load, "missing asset");
	let attempt = failure();
	let module = |locale, path, error| Failure::Module {
		locale,
		path,
		error,
	};
	let first = module("de", "hud.ftl", attempt.clone());
	assert_eq!(first, module("de", "hud.ftl", attempt.clone()));
	assert_ne!(first, module("es", "hud.ftl", attempt.clone()));
	assert_ne!(first, module("de", "menu.ftl", attempt.clone()));
	assert_ne!(first, module("de", "hud.ftl", failure()));
	assert_eq!(first.as_error().to_string(), "missing asset");
	assert!(first.l10n_error().is_none());
	assert_eq!(first.locale(), "de");
}

#[test]
fn final_fluent_errors_distinguish_call_sites_and_error_order() {
	let call = |error: L10nError| Failure::Message {
		locale: "es",
		error: error.into(),
	};
	let format = |id: &str, attr: Option<&str>, errors: &[&str]| {
		call(L10nError::Format {
			id: id.into(),
			attribute: attr.map(str::to_owned),
			errors: errors.iter().map(|e| (*e).into()).collect(),
		})
	};
	let first = format("title", None, &["name", "amount"]);
	assert_eq!(first, format("title", None, &["name", "amount"]));
	assert_ne!(first, format("title", None, &["amount", "name"]));
	assert_ne!(first, format("title", Some("hint"), &["name", "amount"]));
	assert_ne!(first, format("caption", None, &["name", "amount"]));
	assert_ne!(
		missing("es", "title"),
		call(L10nError::MessageHasNoValue { id: "title".into() })
	);
	assert_ne!(missing("es", "title"), missing("es", "caption"));

	let fluent = first.l10n_error().unwrap();
	assert!(ptr::eq(
		fluent,
		first.source().unwrap().downcast_ref().unwrap()
	));
	assert!(ptr::eq(fluent, first.as_error().downcast_ref().unwrap()));

	// Non-formatting variants are classified by kind, without comparing file data.
	assert_eq!(
		call(L10nError::Builtins("one".into())),
		call(L10nError::Builtins("two".into()))
	);
	let bytes = String::from_utf8(vec![11, 22, 33, 255]).unwrap_err();
	let error = call(L10nError::InvalidUtf8(bytes));
	assert!(!format!("{error:?} {error}").contains("11, 22, 33, 255"));
}

#[derive(Debug)]
struct Provider(ModuleLoadError);

impl fmt::Display for Provider {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("provider failure")
	}
}

impl Error for Provider {
	fn source(&self) -> Option<&(dyn Error + 'static)> {
		Some(&self.0)
	}
}

#[test]
fn provider_and_fluent_causes_remain_the_original_borrowed_values() {
	fn check<T: Error + Send + Sync>() {}

	check::<Failure>();

	let error = || L10nError::MessageNotFound {
		id: "caption".into(),
	};
	let nested = Provider(ModuleLoadError::Upstream(Box::new(error())));
	let module = ModuleFailure::new(ModuleFailureStage::Parse, nested);
	let failure = Failure::Module {
		locale: "es",
		path: "hud.ftl",
		error: module.clone(),
	};
	let provider = module.as_error().downcast_ref::<Provider>().unwrap();
	let original = provider.0.l10n_error().unwrap();
	assert!(ptr::eq(
		provider,
		failure.source().unwrap().downcast_ref().unwrap()
	));
	assert!(ptr::eq(original, failure.l10n_error().unwrap()));
	assert!(ptr::eq(original, module.l10n_error().unwrap()));

	let direct = ModuleFailure::new(ModuleFailureStage::Parse, error());
	assert!(ptr::eq(
		direct.l10n_error().unwrap(),
		direct.as_error().downcast_ref().unwrap()
	));
}

fn excluded(path: &'static str, source: &str, hint: bool) -> Failure {
	use crate::__fluent_codegen::{ArgumentInfo, ArgumentKind, MessageInfo};

	const TITLE: MessageInfo = MessageInfo {
		key: "title",
		attribute: None,
		arguments: &[ArgumentInfo {
			name: "name",
			parameter: "name",
			kind: ArgumentKind::String,
		}],
		elements: &[],
		__has_value: true,
	};
	const HINT: MessageInfo = MessageInfo {
		attribute: Some("hint"),
		arguments: &[],
		..TITLE
	};
	let play = MessageContract {
		message: "play",
		attribute: None,
		vars: &[],
		bool_vars: &[],
		elements: &[],
	};
	let contracts = [
		play,
		MessageContract {
			message: "title",
			vars: &["name"],
			..play
		},
		MessageContract {
			message: "title",
			attribute: Some("hint"),
			..play
		},
	];
	let expected: &[(&str, &[&str])] = &[
		("play", &[]),
		("title", &["variable:name"]),
		("title.hint", &[]),
	];
	let report = crate::__fluent_codegen::__accept_module(
		path,
		source.as_bytes(),
		expected,
		&[TITLE, HINT],
		&contracts,
	)
	.unwrap();
	let error = report
		.__require(if hint { &HINT } else { &TITLE })
		.unwrap_err();

	Failure::Message {
		locale: "es",
		error,
	}
}

#[test]
fn exclusions_compare_only_the_requested_record_and_its_underlying_violations() {
	let old = "play = Jugar\ntitle = Hola { $who }\n    .hint = Help\n";
	let moved = format!("obsolete = X\n\n{old}other = {{ title }}\n");
	let issue = excluded("hud.ftl", old, false);
	assert_eq!(issue, excluded("hud.ftl", &moved, false));
	assert_ne!(issue, excluded("menu.ftl", old, false));
	assert_ne!(issue, excluded("hud.ftl", old, true));
	assert_ne!(
		issue,
		excluded("hud.ftl", &old.replace("$who", "$other"), false)
	);
	assert!(matches!(
		issue.l10n_error(),
		Some(L10nError::Validation { .. })
	));

	let Failure::Message {
		error: FormatError::Excluded(request),
		..
	} = &issue
	else {
		panic!()
	};
	assert!(ptr::eq(
		request,
		issue.source().unwrap().downcast_ref().unwrap()
	));

	let annotated =
		"play = Jugar\n# @arg $name (Number)\ntitle = Hola { $name }\n    .hint = Help\n";
	let issue = excluded("hud.ftl", annotated, false);
	assert_eq!(
		issue,
		excluded("hud.ftl", &format!("\n\n{annotated}"), false)
	);
	assert_ne!(
		issue,
		excluded("hud.ftl", &annotated.replace("Number", "Bool"), false)
	);
	assert!(issue.l10n_error().is_none());
}

#[test]
fn event_and_component_share_one_failure_slice() {
	let status = failed();
	let OwnedStatus::Failed { failures } = &status else {
		panic!()
	};
	let event = BindingFailed::<TestCatalog> {
		entity: World::new().spawn_empty().id(),
		target: TypeId::of::<Text>(),
		scope: TypeId::of::<TestCatalog>(),
		failures: failures.clone(),
	};
	let BindingStatus::Failed { failures } = status.status() else {
		panic!()
	};
	assert!(ptr::eq(failures, event.failures.as_ref()));
	assert!(Arc::ptr_eq(&event.failures, &event.clone().failures));
}

#[test]
fn summary_rebuilds_only_from_the_selected_entities() {
	let mut world = World::new();
	let entities: Vec<_> = (0..100).map(|_| world.spawn_empty().id()).collect();
	let mut bindings: Vec<_> = entities
		.iter()
		.map(|_| {
			let mut binding =
				Localized::<Text, TestCatalog>::new(|_| panic!("observation must be passive"));
			binding.requested = Some("es");
			binding.status = failed();
			binding
		})
		.collect();

	let summary = binding_summary(entities.iter().copied().zip(&bindings));
	assert_eq!(summary.groups.len(), 1);
	assert_eq!(summary.groups[0].entities, entities);
	assert_eq!(summary.groups[0].requested_locale, "es");

	for binding in &mut bindings[..70] {
		binding.status = OwnedStatus::Ready {
			locale: "de",
			fallback_cause: Some(Arc::new(missing("es", "play"))),
		};
	}

	let summary = binding_summary(entities.iter().copied().zip(&bindings));
	assert_eq!(summary.groups.len(), 2);
	assert_eq!(summary.groups[0].entities, entities[..70]);
	assert_eq!(summary.groups[1].entities, entities[70..]);
	assert!(matches!(
		summary.groups[0].status,
		BindingStatus::Ready {
			locale: "de",
			fallback_cause: Some(_)
		}
	));

	let mut subset = binding_summary(entities.iter().copied().zip(&bindings).skip(68).take(5));
	assert_eq!(subset.groups[0].entities, entities[68..70]);
	assert_eq!(subset.groups[1].entities, entities[70..73]);

	let mut span = Localized::<TextSpan, TestCatalog>::new(|_| panic!());
	span.requested = Some("es");
	span.status = failed();
	subset.extend([(entities[71], &span)]);
	assert_eq!(subset.groups.len(), 3);
	assert_eq!(subset.groups[2].target, TypeId::of::<TextSpan>());

	for binding in &mut bindings {
		binding.status = OwnedStatus::Ready {
			locale: "es",
			fallback_cause: None,
		};
	}
	bindings[0].status = OwnedStatus::Waiting;
	assert!(
		binding_summary(entities.iter().copied().zip(&bindings))
			.groups
			.is_empty()
	);
}

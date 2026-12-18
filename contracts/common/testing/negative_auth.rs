//! Negative authorisation checks shared by every contract's test suite.
//!
//! Included with `#[path]` rather than published as a crate: it is test code,
//! and each contract compiles it against its own matrix.
//!
//! A contract's `AUTH_MATRIX` says who each function demands, and `run_case`
//! makes one successful call to it. The host records that call, arguments
//! included, so the same call can be replayed by someone who may not make it.
//! A new privileged function therefore gets its negative test from its matrix
//! row, and `undeclared` fails when the row is missing.

extern crate std;

use soroban_sdk::{
    testutils::{Address as _, AuthorizedFunction},
    xdr::{ScErrorType, ScVal},
    Address, Env, Error, IntoVal, Symbol, TryFromVal, Val, Vec,
};

/// `NotAuthorized` in every contract's error enum.
const NOT_AUTHORIZED: u32 = 3;

/// The public functions of every `#[contractimpl]` block in `source`.
fn public_functions(source: &str) -> std::vec::Vec<&str> {
    let mut functions = std::vec::Vec::new();
    for block in source.split("#[contractimpl]").skip(1) {
        let block = block.split("\n}").next().unwrap();
        functions.extend(
            block
                .lines()
                .filter_map(|line| line.strip_prefix("    pub fn "))
                .map(|line| line.split('(').next().unwrap()),
        );
    }
    functions
}

/// Asserts the matrix lists exactly the functions the contract exports.
pub fn assert_matrix_is_complete(source: &str, matrix: &[&str]) {
    let functions = public_functions(source);
    assert!(!functions.is_empty(), "found no public functions");
    for function in &functions {
        assert!(
            matrix.contains(function),
            "`{function}` has no AUTH_MATRIX row, so nothing tests who may call it",
        );
    }
    for function in matrix {
        assert!(
            functions.contains(function),
            "AUTH_MATRIX lists `{function}`, which the contract does not export",
        );
    }
}

/// One recorded call, independent of the `Env` it was made in.
pub struct Call {
    function: std::string::String,
    args: std::vec::Vec<ScVal>,
}

impl Call {
    /// The call the host last saw `function` authorised for. Read it before
    /// anything else is invoked on `env`.
    pub fn recorded(env: &Env, function: &str) -> Self {
        let args = env
            .auths()
            .into_iter()
            .find_map(|(_, invocation)| match invocation.function {
                AuthorizedFunction::Contract((_, name, args))
                    if name == Symbol::new(env, function) =>
                {
                    Some(args)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("the host recorded no authorisation for `{function}`"));
        Self {
            function: function.into(),
            args: args
                .iter()
                .map(|arg| ScVal::try_from_val(env, &arg).unwrap())
                .collect(),
        }
    }

    /// Repeats the call, optionally naming another caller. The caller is the
    /// first argument of every privileged function.
    fn replay(&self, env: &Env, contract: &Address, caller: Option<&Address>) -> Option<Error> {
        let mut args: Vec<Val> = Vec::new(env);
        for arg in &self.args {
            args.push_back(Val::try_from_val(env, arg).unwrap());
        }
        if let Some(caller) = caller {
            assert!(
                matches!(self.args[0], ScVal::Address(_)),
                "`{}` does not take its caller first",
                self.function,
            );
            args.set(0, caller.into_val(env));
        }
        env.try_invoke_contract::<Val, Error>(contract, &Symbol::new(env, &self.function), args)
            .err()
            .map(|error| error.unwrap_or_else(|error| panic!("aborted without a code: {error:?}")))
    }

    /// Someone else, signing for themselves, must be told `NotAuthorized`.
    ///
    /// `own_record` is for functions with no stored owner to compare with: the
    /// caller acts only on a record keyed by their own address, so a stranger
    /// is a legitimate caller and the missing signature is what protects it.
    pub fn assert_stranger_is_refused(&self, env: &Env, contract: &Address, own_record: bool) {
        env.mock_all_auths();
        let refusal = self.replay(env, contract, Some(&Address::generate(env)));
        let not_authorized = refusal == Some(Error::from_contract_error(NOT_AUTHORIZED));
        if own_record {
            assert!(
                !not_authorized,
                "`{}` does check its caller; remove it from OWN_RECORD",
                self.function,
            );
        } else {
            assert!(
                not_authorized,
                "`{}` must refuse a stranger with NotAuthorized, got {refusal:?}",
                self.function,
            );
        }
    }

    /// Naming the right caller without their signature must fail in the host,
    /// not with an error the contract raised for some other reason.
    pub fn assert_signature_is_required(&self, env: &Env, contract: &Address) {
        env.set_auths(&[]);
        let refusal = self
            .replay(env, contract, None)
            .unwrap_or_else(|| panic!("`{}` succeeded without a signature", self.function));
        assert!(
            !refusal.is_type(ScErrorType::Contract),
            "`{}` failed with {refusal:?} before asking for a signature",
            self.function,
        );
    }
}

/// Drops nothing, so the fixture's `Env` writes no snapshot: these runs repeat
/// calls the matrix test already snapshots. The SDK's own switch is set per
/// clone of an `Env`, and a fixture's clients each hold one.
pub fn finish_without_snapshot<F>(fixture: F) {
    std::mem::forget(fixture);
}

// Hosted disposable fixture only. Compile separately against old and new core.rs.
#[path = "../src/core.rs"]
mod core;
use std::path::PathBuf;
#[test]
#[ignore = "only run via explicitly isolated Windows setup upgrade smoke"]
fn hosted_upgrade_fixture() {
    assert_eq!(std::env::var("GITHUB_ACTIONS").as_deref(), Ok("true"));
    let p=PathBuf::from(std::env::var("FINANSES_CI_VAULT_PATH").unwrap());
    assert_eq!(p.file_name().unwrap(), "vault.sqlite3");
    let profile=std::env::var("FINANSES_PROFILE").unwrap();
    assert!(profile.starts_with("ci-upgrade-") && profile.len()<=40);
    let expected=PathBuf::from(std::env::var("APPDATA").unwrap())
        .join("com.familyfinance.local").join("profiles").join(&profile).join("vault.sqlite3");
    assert_eq!(p,expected);
    let pass="CI-disposable-fixture-password-2027";
    let name="CI synthetic Windows upgrade fixture";
    let month="2026-12";
    match std::env::var("FINANSES_CI_VAULT_ACTION").unwrap().as_str() {
        "create" => {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            assert!(!core::exists(&p).unwrap(), "QA profile must not already have a vault");
            let (mut session,_recovery)=core::setup(&p,name.to_string(),core::Role::Owner,pass).unwrap();
            let base=core::empty();let mut next=base.clone();
            next["groceries"]=serde_json::json!([{"id":"ci-grocery-upgrade","name":"CI synthetic grocery","amount":321,"done":true}]);
            core::save(&mut session.vault,month,&base,&next).unwrap();
            session.persist(&p).unwrap();
            assert!(core::exists(&p).unwrap());
        }
        "verify" => {
            let session=core::unlock(&p,pass).expect("existing encrypted synthetic vault should unlock");
            assert_eq!(session.vault.name,name);
            let state=core::get(&session.vault,month).unwrap();
            let rows=state["groceries"].as_array().unwrap();
            assert_eq!(rows.len(),1);
            assert_eq!(rows[0]["id"],"ci-grocery-upgrade");
            assert_eq!(rows[0]["amount"].as_f64(),Some(321.0));
            assert_eq!(rows[0]["done"].as_bool(),Some(true));
        }
        _=>panic!("invalid fixture action"),
    }
    println!("Synthetic encrypted vault fixture: PASS");
}


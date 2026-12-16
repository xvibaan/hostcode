//! V20 approval gate. Original, zero dependencies.
//! Safe work advances, doubt holds for the owner, dangerous or
//! unknown actions are denied. The gate never bypasses approval.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Action{Read,Write,RunCommand,Network,Publish,Payment,SecretAccess,Unknown}
#[derive(Debug,Clone,PartialEq,Eq)]
pub enum Decision{Allow,Hold(String),Deny(String)}
pub fn decide(action:Action,trusted:bool,owner_approved:bool)->Decision{
 match action{
  Action::Unknown=>Decision::Deny("unknown action".into()),
  Action::Payment|Action::SecretAccess|Action::Publish=>{
   if owner_approved{Decision::Allow}else{Decision::Hold("owner approval required".into())}}
  Action::Read=>Decision::Allow,
  Action::Write|Action::RunCommand|Action::Network=>{
   if !trusted{Decision::Hold("workspace not trusted".into())}
   else if owner_approved{Decision::Allow}
   else{Decision::Hold("approval required".into())}}}}
#[cfg(test)]mod tests{use super::*;
 #[test]fn read_allowed(){assert_eq!(decide(Action::Read,false,false),Decision::Allow);}
 #[test]fn write_held_untrusted(){assert!(matches!(decide(Action::Write,false,true),Decision::Hold(_)));}
 #[test]fn write_allowed_trusted_approved(){assert_eq!(decide(Action::Write,true,true),Decision::Allow);}
 #[test]fn payment_always_held_without_owner(){assert!(matches!(decide(Action::Payment,true,false),Decision::Hold(_)));}
 #[test]fn publish_held(){assert!(matches!(decide(Action::Publish,true,false),Decision::Hold(_)));}
 #[test]fn unknown_denied(){assert!(matches!(decide(Action::Unknown,true,true),Decision::Deny(_)));}
}

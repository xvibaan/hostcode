//! V16 browser verification gate. Original, zero dependencies.
//! A claimed pass without evidence is rejected: every required check
//! must carry an observed result before the verdict can be Pass.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Check{PageLoaded,ConsoleClean,NetworkOk,ContentVisible}
#[derive(Debug,Clone,PartialEq,Eq)]
pub enum Verdict{Pass,Fail(String),Incomplete(Vec<Check>)}
#[derive(Debug,Default)]
pub struct Verification{results:Vec<(Check,bool,String)>}
impl Verification{
 pub fn new()->Self{Self::default()}
 pub fn record(&mut self,check:Check,ok:bool,evidence:&str){
  self.results.retain(|(c,_,_)|*c!=check);
  self.results.push((check,ok,evidence.into()));}
 pub fn verdict(&self)->Verdict{
  let required=[Check::PageLoaded,Check::ConsoleClean,Check::NetworkOk,Check::ContentVisible];
  let missing:Vec<Check>=required.iter().cloned()
   .filter(|c|!self.results.iter().any(|(r,_,e)|r==c&&!e.trim().is_empty())).collect();
  if !missing.is_empty(){return Verdict::Incomplete(missing)}
  for (c,ok,e) in &self.results{if !ok{return Verdict::Fail(format!("{c:?}: {e}"))}}
  Verdict::Pass}
 pub fn summary(&self)->String{format!("{} checks recorded, verdict {:?}",self.results.len(),self.verdict())}
}
#[cfg(test)]mod tests{use super::*;
 fn full()->Verification{let mut v=Verification::new();
  v.record(Check::PageLoaded,true,"title seen");v.record(Check::ConsoleClean,true,"0 errors");
  v.record(Check::NetworkOk,true,"200");v.record(Check::ContentVisible,true,"heading");v}
 #[test]fn empty_is_incomplete(){assert!(matches!(Verification::new().verdict(),Verdict::Incomplete(_)));}
 #[test]fn full_evidence_passes(){assert_eq!(full().verdict(),Verdict::Pass);}
 #[test]fn blank_evidence_not_counted(){let mut v=full();v.record(Check::NetworkOk,true,"  ");
  assert!(matches!(v.verdict(),Verdict::Incomplete(_)));}
 #[test]fn failure_named(){let mut v=full();v.record(Check::ConsoleClean,false,"TypeError x");
  match v.verdict(){Verdict::Fail(m)=>assert!(m.contains("TypeError")),x=>panic!("{x:?}")}}
 #[test]fn summary_counts(){assert!(full().summary().contains("4 checks"));}
}

//! V24 doctor diagnostics. Original, zero dependencies.
//! Every check carries a label and detail; the summary counts
//! honestly instead of hiding warnings behind an all-green claim.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Health{Pass,Warn,Fail}
#[derive(Debug,Clone)]
pub struct CheckResult{pub name:String,pub health:Health,pub detail:String}
#[derive(Debug,Default)]
pub struct Doctor{results:Vec<CheckResult>}
impl Doctor{
 pub fn new()->Self{Self::default()}
 pub fn results(&self)->&[CheckResult]{&self.results}
 pub fn clear(&mut self){self.results.clear()}
 pub fn check(&mut self,name:&str,health:Health,detail:&str){
  self.results.push(CheckResult{name:name.into(),health,detail:detail.into()});}
 pub fn counts(&self)->(usize,usize,usize){
  let c=|h:Health|self.results.iter().filter(|r|r.health==h).count();
  (c(Health::Pass),c(Health::Warn),c(Health::Fail))}
 pub fn healthy(&self)->bool{!self.results.is_empty()&&self.counts().2==0}
 pub fn report(&self)->String{
  let (p,w,f)=self.counts();
  let mut out=format!("doctor: {p} pass, {w} warn, {f} fail\n");
  for r in &self.results{out.push_str(&format!("[{:?}] {}: {}\n",r.health,r.name,r.detail));}
  out}
}
#[cfg(test)]mod tests{use super::*;
 #[test]fn counts_honest(){let mut d=Doctor::new();d.check("a",Health::Pass,"ok");
  d.check("b",Health::Warn,"slow");d.check("c",Health::Fail,"down");
  assert_eq!(d.counts(),(1,1,1));assert!(!d.healthy());}
 #[test]fn warn_still_healthy_but_shown(){let mut d=Doctor::new();d.check("a",Health::Warn,"slow");
  assert!(d.healthy());assert!(d.report().contains("1 warn"));}
 #[test]fn empty_not_healthy(){assert!(!Doctor::new().healthy());}
 #[test]fn report_names_failures(){let mut d=Doctor::new();d.check("db",Health::Fail,"no table");
  assert!(d.report().contains("db: no table"));}
}

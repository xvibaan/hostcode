//! V19 task board. Original, zero dependencies.
//! A task closes only after verification, and only one round may be
//! active at a time: finishing work never auto-starts more work.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum TaskState{Open,Active,Verified,Blocked}
#[derive(Debug,Clone)]
pub struct Task{pub id:u64,pub title:String,pub state:TaskState,pub proof:String}
#[derive(Debug,Default)]
pub struct Board{tasks:Vec<Task>,next:u64}
impl Board{
 pub fn new()->Self{Self{next:1,..Default::default()}}
 pub fn tasks(&self)->&[Task]{&self.tasks}
 pub fn add(&mut self,title:&str)->u64{let id=self.next;self.next+=1;
  self.tasks.push(Task{id,title:title.into(),state:TaskState::Open,proof:String::new()});id}
 pub fn activate(&mut self,id:u64)->Result<(),String>{
  if self.tasks.iter().any(|t|t.state==TaskState::Active){return Err("a round is already active".into())}
  match self.tasks.iter_mut().find(|t|t.id==id){
   Some(t) if t.state==TaskState::Open=>{t.state=TaskState::Active;Ok(())}
   _=>Err("task not open".into())}}
 pub fn verify_close(&mut self,id:u64,proof:&str)->Result<(),String>{
  if proof.trim().is_empty(){return Err("proof required to close".into())}
  match self.tasks.iter_mut().find(|t|t.id==id){
   Some(t) if t.state==TaskState::Active=>{t.state=TaskState::Verified;t.proof=proof.into();Ok(())}
   _=>Err("task not active".into())}}
 pub fn block(&mut self,id:u64,why:&str)->bool{
  match self.tasks.iter_mut().find(|t|t.id==id){
   Some(t)=>{t.state=TaskState::Blocked;t.proof=why.into();true}None=>false}}
 pub fn open_count(&self)->usize{self.tasks.iter().filter(|t|t.state!=TaskState::Verified).count()}
}
#[cfg(test)]mod tests{use super::*;
 #[test]fn one_active_round(){let mut b=Board::new();let a=b.add("a");let c=b.add("c");
  b.activate(a).unwrap();assert!(b.activate(c).is_err());}
 #[test]fn close_needs_proof(){let mut b=Board::new();let a=b.add("a");b.activate(a).unwrap();
  assert!(b.verify_close(a," ").is_err());assert!(b.verify_close(a,"tests pass").is_ok());}
 #[test]fn open_until_verified(){let mut b=Board::new();let a=b.add("a");b.add("c");
  assert_eq!(b.open_count(),2);b.activate(a).unwrap();b.verify_close(a,"ok").unwrap();
  assert_eq!(b.open_count(),1);}
 #[test]fn blocked_stays_open(){let mut b=Board::new();let a=b.add("a");
  assert!(b.block(a,"waiting"));assert_eq!(b.open_count(),1);}
 #[test]fn unknown_task_rejected(){let mut b=Board::new();assert!(b.activate(99).is_err());}
}

//! V25 manager dashboard. Original, zero dependencies.
//! One honest owner summary: what is done, what is blocked, what
//! waits for approval. Counts come from the real modules.
use crate::board::Board;
use crate::doctor::Doctor;
use crate::manager::Manager;
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Summary{pub missions_done:usize,pub missions_blocked:usize,
 pub tasks_open:usize,pub health_failures:usize,pub approval_holds:usize}
pub fn summarize(manager:&Manager,board:&Board,doctor:&Doctor,approval_holds:usize)->Summary{
 let (_,_,done,blocked)=manager.counts();
 Summary{missions_done:done,missions_blocked:blocked,tasks_open:board.open_count(),
  health_failures:doctor.counts().2,approval_holds}}
impl Summary{
 pub fn headline(&self)->String{
  if self.health_failures>0{format!("attention: {} health failure(s)",self.health_failures)}
  else if self.approval_holds>0{format!("waiting: {} approval hold(s)",self.approval_holds)}
  else if self.tasks_open>0{format!("in progress: {} open task(s)",self.tasks_open)}
  else{"all clear".into()}}
 pub fn render(&self)->String{format!(
  "HostCode dashboard\n{}\nmissions done {} blocked {}\ntasks open {}\nhealth failures {}\napproval holds {}\n",
  self.headline(),self.missions_done,self.missions_blocked,self.tasks_open,
  self.health_failures,self.approval_holds)}
}
#[cfg(test)]mod tests{use super::*;use crate::doctor::Health;
 #[test]fn summary_counts(){let mut m=Manager::new(2);m.add_team("a",2).unwrap();
  let id=m.queue("x","a").unwrap();m.start_round();m.finish(id,true);
  let mut b=Board::new();b.add("t");
  let s=summarize(&m,&b,&Doctor::new(),0);
  assert_eq!(s.missions_done,1);assert_eq!(s.tasks_open,1);}
 #[test]fn headline_priority(){let s=Summary{missions_done:0,missions_blocked:0,tasks_open:3,health_failures:1,approval_holds:2};
  assert!(s.headline().contains("health"));}
 #[test]fn headline_holds(){let s=Summary{missions_done:0,missions_blocked:0,tasks_open:3,health_failures:0,approval_holds:2};
  assert!(s.headline().contains("approval"));}
 #[test]fn all_clear(){let s=Summary{missions_done:5,missions_blocked:0,tasks_open:0,health_failures:0,approval_holds:0};
  assert_eq!(s.headline(),"all clear");assert!(s.render().contains("missions done 5"));}
 #[test]fn doctor_failures_flow(){let mut d=Doctor::new();d.check("db",Health::Fail,"x");
  let s=summarize(&Manager::new(1),&Board::new(),&d,0);assert_eq!(s.health_failures,1);}
}

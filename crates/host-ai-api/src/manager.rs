//! V15 manager: bounded parallel teams. Original, zero dependencies.
//! Rules: every team has at least two agents, parallel work is capped,
//! and finishing a round never auto-starts the next one.
#[derive(Debug,Clone,PartialEq,Eq)]
pub enum MissionState{Queued,Running,Done,Blocked}
#[derive(Debug,Clone)]
pub struct Mission{pub id:u64,pub title:String,pub team:String,pub state:MissionState}
#[derive(Debug,Clone)]
pub struct Team{pub name:String,pub agents:usize}
#[derive(Debug,Default)]
pub struct Manager{teams:Vec<Team>,missions:Vec<Mission>,next:u64,pub max_parallel:usize,round_open:bool}
impl Manager{
 pub fn new(max_parallel:usize)->Self{Self{max_parallel:max_parallel.max(1),next:1,..Default::default()}}
 pub fn teams(&self)->&[Team]{&self.teams}
 pub fn missions(&self)->&[Mission]{&self.missions}
 pub fn is_round_open(&self)->bool{self.round_open}
 pub fn add_team(&mut self,name:&str,agents:usize)->Result<(),String>{
  if agents<2{return Err("team needs at least two agents".into())}
  if self.teams.iter().any(|t|t.name==name){return Err("duplicate team".into())}
  self.teams.push(Team{name:name.into(),agents});Ok(())}
 pub fn queue(&mut self,title:&str,team:&str)->Result<u64,String>{
  if !self.teams.iter().any(|t|t.name==team){return Err("unknown team".into())}
  let id=self.next;self.next+=1;
  self.missions.push(Mission{id,title:title.into(),team:team.into(),state:MissionState::Queued});Ok(id)}
 pub fn running(&self)->usize{self.missions.iter().filter(|m|m.state==MissionState::Running).count()}
 /// Start queued missions up to the parallel cap. Explicit call only:
 /// nothing here is invoked automatically when a mission finishes.
 pub fn start_round(&mut self)->usize{
  if self.round_open{return 0}
  self.round_open=true;let mut started=0;let mut running=self.running();
  for m in self.missions.iter_mut(){
   if running>=self.max_parallel{break}
   if m.state==MissionState::Queued{m.state=MissionState::Running;started+=1;running+=1}}
  started}
 pub fn finish(&mut self,id:u64,ok:bool)->bool{
  for m in self.missions.iter_mut(){if m.id==id&&m.state==MissionState::Running{
   m.state=if ok{MissionState::Done}else{MissionState::Blocked};return true}}false}
 pub fn close_round(&mut self){self.round_open=false}
 pub fn counts(&self)->(usize,usize,usize,usize){
  let c=|s:&MissionState|self.missions.iter().filter(|m|&m.state==s).count();
  (c(&MissionState::Queued),c(&MissionState::Running),c(&MissionState::Done),c(&MissionState::Blocked))}
}
#[cfg(test)]mod tests{use super::*;
 #[test]fn team_needs_two_agents(){let mut m=Manager::new(2);assert!(m.add_team("a",1).is_err());assert!(m.add_team("a",2).is_ok());}
 #[test]fn unknown_team_rejected(){let mut m=Manager::new(2);assert!(m.queue("x","nope").is_err());}
 #[test]fn parallel_cap_respected(){let mut m=Manager::new(2);m.add_team("a",2).unwrap();
  for i in 0..5{m.queue(&format!("t{i}"),"a").unwrap();}
  assert_eq!(m.start_round(),2);assert_eq!(m.running(),2);}
 #[test]fn no_auto_next_round(){let mut m=Manager::new(1);m.add_team("a",2).unwrap();
  let a=m.queue("one","a").unwrap();m.queue("two","a").unwrap();
  assert_eq!(m.start_round(),1);assert!(m.finish(a,true));
  assert_eq!(m.start_round(),0); // round still open: no loop
  m.close_round();assert_eq!(m.start_round(),1);}
 #[test]fn counts_honest(){let mut m=Manager::new(2);m.add_team("a",3).unwrap();
  let a=m.queue("x","a").unwrap();m.queue("y","a").unwrap();m.start_round();m.finish(a,false);
  assert_eq!(m.counts(),(0,1,0,1));}
}

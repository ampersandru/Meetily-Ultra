import {CheckCircle2,type LucideIcon} from 'lucide-react';
export function TranscriptionCardHeader({title,description,icon:Icon,badges=[],active,available,mode}:{title:string;description:string;icon:LucideIcon;badges?:string[];active:boolean;available:boolean;mode:string}){
 return <div className="flex flex-wrap items-start justify-between gap-3">
  <div className="flex min-w-0 flex-1 items-start gap-3"><Icon className="mt-0.5 h-5 w-5 shrink-0 text-af-accent"/><div>
   <div className="flex flex-wrap items-center gap-2"><h4 className="font-semibold">{title}</h4>{badges.map(badge=><span key={badge} className="rounded-full border border-af-accent/30 px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-af-accent">{badge}</span>)}</div>
   <p className="mt-1 text-sm text-[var(--af-text-2)]">{description}</p>
  </div></div>
  {active?<span className="inline-flex shrink-0 items-center gap-1.5 rounded-full border border-af-accent/40 bg-af-accent/10 px-2.5 py-1 text-xs font-medium text-af-accent"><CheckCircle2 className="h-3.5 w-3.5"/>{'Selected for '+mode}</span>
   :available?<span className="rounded-full border border-[var(--af-border-strong)] px-2.5 py-1 text-xs font-medium text-[var(--af-text-2)]">Click to select</span>:<span className="text-xs text-[var(--af-text-3)]">Download below</span>}
 </div>;
}

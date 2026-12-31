import { useState, useLayoutEffect, useRef } from "react"
import { ArrowRight, Calendar, ChevronDown, ChevronRight, CreditCard, Eye, EyeOff, FileSpreadsheet, Heart, Lock, PiggyBank, Plus, Settings2, ShoppingCart, AlertOctagon, AlertTriangle, Target, NotepadText } from "lucide-react"
import { Button } from "@/components/ui/button"
import { calculateFinance, formatCurrency } from "@/lib/calculations"
import { cn } from "@/lib/utils"
import type { MonthlyPlanState, User, GoalItem } from "@/types/finance"

interface DashboardViewProps {
  state: MonthlyPlanState
  selectedMonth: string
  currentUser: User | null
  onUpdateState: (newState: MonthlyPlanState) => void
  onOpenEditModal: () => void
  onOpenStatsModal: () => void
  onOpenTBankModal: () => void
  onOpenMemoModal: () => void
  onOpenDepositGoalModal: (goal: GoalItem) => void
  onNavigateTab: (tab: string) => void
}

const money = formatCurrency
const clampPct = (n: number) => Number.isFinite(n) ? Math.min(100, Math.max(0, n)) : 0
const Money = ({ value, className }: {value: number; className?: string}) => <span className={cn("finance-money tabular-nums", className)}>{money(value)}</span>
const MoneyLine = ({ label, value, className }: {label: string; value: number; className?: string}) => <div className={cn("finance-money-line", className)}><span>{label}</span><Money value={value}/></div>

// A two-line heading keeps dense goal grids stable. The real text, tooltip and
// a keyboard/touch button remain available; expanding a title never edits it.
function GoalName({ name }: { name: string }) {
  const [expanded, setExpanded] = useState(false)
  const [clipped, setClipped] = useState(false)
  const textRef = useRef<HTMLSpanElement>(null)
  useLayoutEffect(() => {
    if (expanded || !textRef.current) return
    const node = textRef.current
    let live = true
    const measure = () => { if (live) setClipped(node.scrollHeight > node.clientHeight + 1) }
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(node)
    void document.fonts?.ready.then(measure)
    return () => { live = false; observer.disconnect() }
  }, [name, expanded])
  const canToggle = clipped || expanded
  return <h4 className="finance-goal-name"><button type="button" className="finance-goal-title-button" data-testid="goal-name-toggle" data-clipped={clipped ? "true" : "false"} disabled={!canToggle} title={name} aria-label={canToggle ? `${expanded ? 'Свернуть' : 'Показать полностью'} название цели: ${name}` : name} aria-expanded={canToggle ? expanded : undefined} onClick={()=>setExpanded(v=>!v)}><span ref={textRef} data-testid="goal-name-text" className={cn("finance-goal-title-text",expanded&&"is-expanded")}>{name}</span>{canToggle&&<ChevronDown className={cn("size-4 shrink-0 text-muted-foreground",expanded&&"rotate-180")} aria-hidden="true"/>}</button></h4>
}

export function DashboardView({ state, selectedMonth, currentUser, onOpenEditModal, onOpenTBankModal, onOpenMemoModal, onOpenDepositGoalModal, onNavigateTab }: DashboardViewProps) {
  const isAdmin = currentUser?.username?.toLowerCase() === "owner"
  const [showSecretGoals, setShowSecretGoals] = useState(true)
  const [showPhases, setShowPhases] = useState(false)
  const calc = calculateFinance(state)
  const spent = calc.spentGroc + calc.spentWants + calc.spentUnplan
  const spendingLimit = calc.allocatedGroc + calc.allocatedWants + calc.allocatedUnplan
  const remaining = calc.remGroc + calc.remWants + calc.remUnplan
  const advanceDeficit = Math.max(0, calc.phase1Deductions - calc.incAdv)
  const salaryDeficit = Math.max(0, calc.phase2Deductions - calc.incSal)
  const hasDeficit = advanceDeficit > 0 || salaryDeficit > 0
  const validDistribution = !(Math.abs(calc.totalPct - 100) > 0.1)
  const goals = state.goals || []
  const visibleGoals = goals.filter(g => !g.isSecret || (isAdmin && showSecretGoals))
  const hasSecretGoals = isAdmin && goals.some(g=>g.isSecret)

  // Preserve the established phase transfer and rounding logic. Hidden/private names never reach the participant UI.
  function goalTransfers(phase: "advance" | "salary") {
    const phaseTotal = phase === "advance" ? calc.goalsAdvTotal : calc.goalsSalTotal
    const ratio = phase === "advance" ? calc.rAdv : calc.rSal
    let distributed = 0
    const transfers = goals.map((goal, index) => {
      const monthly = Math.round(goal.target / (goal.months > 0 ? goal.months : 12))
      const amount = index === goals.length - 1 ? Math.max(0, phaseTotal - distributed) : Math.round(monthly * ratio)
      distributed += amount
      return { goal, amount }
    })
    if (isAdmin && showSecretGoals) return transfers
    const publicTransfers = transfers.filter(({goal})=>!goal.isSecret)
    const secretAmount = transfers.filter(({goal})=>goal.isSecret).reduce((sum,item)=>sum+item.amount,0)
    return secretAmount>0 ? [...publicTransfers,{goal:{id:"secret",name:"Целевые накопления",target:0,months:1,saved:0},amount:secretAmount}] : publicTransfers
  }
  const funds = [
    {id:"groceries", name:"Продукты", icon:ShoppingCart, plan:calc.allocatedGroc, actual:calc.spentGroc, left:calc.remGroc, pct:calc.pG, color:"food", advance:calc.grocAdv, salary:calc.grocSal},
    {id:"wants", name:"Хотелки", icon:Heart, plan:calc.allocatedWants, actual:calc.spentWants, left:calc.remWants, pct:calc.pW, color:"wants", advance:calc.wantsAdv, salary:calc.wantsSal},
    {id:"unplanned", name:"Внеплановые", icon:AlertOctagon, plan:calc.allocatedUnplan, actual:calc.spentUnplan, left:calc.remUnplan, pct:calc.pU, color:"unplanned", advance:calc.unplanAdv, salary:calc.unplanSal},
    {id:"reserve", name:"Накопления", icon:PiggyBank, plan:calc.allocatedSave, actual:null, left:calc.allocatedSave, pct:calc.pS, color:"reserve", advance:calc.saveAdv, salary:calc.saveSal},
  ]
  const phaseInfo = [
    {id:"advance" as const, label:"Аванс", date:"1-е число", income:calc.incAdv, owner:state.incomes?.tAdv||0, partner:state.incomes?.lAdv||0, extra:state.incomes?.extraAdv||0, billName:"ЖКУ",bill:calc.comm,cc:calc.ccAdv,goal:calc.goalsAdvTotal,deduction:calc.phase1Deductions,free:calc.phase1Free,deficit:advanceDeficit, ratio:calc.rAdv},
    {id:"salary" as const,label:"Зарплата",date:"15-е число",income:calc.incSal,owner:state.incomes?.tSal||0,partner:state.incomes?.lSal||0,extra:state.incomes?.extraSal||0,billName:"Аренда",bill:calc.rent,cc:calc.ccSal,goal:calc.goalsSalTotal,deduction:calc.phase2Deductions,free:calc.phase2Free,deficit:salaryDeficit,ratio:calc.rSal},
  ]

  return <div className="finance-overview space-y-4 sm:space-y-5">
    <div className="flex flex-wrap items-start justify-between gap-3">
      <div className="min-w-0"><h2 className="text-[1.5rem] sm:text-[1.75rem] font-semibold tracking-tight">Фонды месяца</h2><p className="text-sm text-muted-foreground mt-1">План и фактические списания по категориям</p></div>
      <div className="finance-overview-actions flex flex-wrap items-center gap-2">
        <Button type="button" variant="outline" size="sm" onClick={onOpenTBankModal}><FileSpreadsheet className="size-4 shrink-0"/> Импорт Т-Банка</Button>
        <Button type="button" variant="outline" size="sm" onClick={onOpenMemoModal}><NotepadText className="size-4 shrink-0"/> Заметки</Button>
        {isAdmin && <Button type="button" size="sm" onClick={onOpenEditModal}><Settings2 className="size-4 shrink-0"/> План</Button>}
      </div>
    </div>
    <section className="finance-surface finance-overview-hero" aria-label="Сводка месячного плана">
      <div className="finance-hero-primary min-w-0"><p className="text-sm font-medium text-muted-foreground">Остаток к расходам по плану</p><Money value={remaining} className={cn("finance-hero-amount",remaining<0&&"finance-negative")} /><p className="text-sm text-muted-foreground"><Money value={spent}/> списано из <Money value={spendingLimit}/></p><p className="text-xs mt-1 text-muted-foreground">Накопления отдельно. Это не баланс счёта.</p></div>
      <div className="finance-hero-metrics"><div><label>Доход · план</label><Money value={calc.totalInc}/></div><div><label>Обязательства и цели · план</label><Money value={calc.totalFixedAndGoals}/></div><div><label>Свободный фонд · план</label><Money value={calc.totalFree}/></div></div>
      <span data-testid="overview-remaining" className="sr-only">{money(remaining)}</span>
    </section>
    {!validDistribution && <div role="alert" className="finance-warning"><AlertTriangle className="size-5 shrink-0"/><div><strong>Распределение составляет {calc.totalPct}%</strong><p>Лимиты рассчитаны по заданным долям, без нормализации до 100%.</p></div>{isAdmin && <Button type="button" variant="outline" size="sm" onClick={onOpenEditModal}>Настроить</Button>}</div>}
    {hasDeficit && <div role="alert" className="finance-warning"><AlertTriangle className="size-5 shrink-0"/><div className="min-w-0"><strong>В плане есть дефицит фазы</strong>{advanceDeficit>0 && <p data-testid="phase-deficit-advance">Аванс: не хватает <Money value={advanceDeficit}/></p>}{salaryDeficit>0 && <p data-testid="phase-deficit-salary">Зарплата: не хватает <Money value={salaryDeficit}/></p>}<p>Свободный фонд рассчитан по текущей методике, отдельно от дефицита.</p></div></div>}
    {calc.ccAmount>0 && <div className="finance-notice"><CreditCard className="size-5 shrink-0"/><div><strong>Кредитная карта: <Money value={calc.ccAmount}/></strong><p>{calc.ccIsPaid?'Отмечена погашенной':'Запланировано погашение'} · {calc.ccPhase==='salary'?'15-е число, зарплата':'1-е число, аванс'}</p></div></div>}
    <section aria-label="Четыре фонда" className="finance-fund-grid">
      {funds.map(f=>{
        const Icon=f.icon, isReserve=f.actual===null, over=!isReserve && f.left<0
        const percent=f.actual!==null && f.plan>0 ? Math.round(f.actual/f.plan*100) : null
        const width=percent===null ? 0 : clampPct(percent)
        const content=<><div className="finance-fund-heading"><Icon className="finance-fund-icon size-5 shrink-0"/><span>{f.name}</span>{!isReserve&&<ChevronRight className="size-4 ml-auto shrink-0 text-muted-foreground"/>}</div><Money value={f.left} className={cn("finance-fund-amount",over&&"finance-negative")}/><p className="finance-fund-sub">{isReserve?'Выделено в план':over?'Превышение лимита':'Остаток'}</p>{!isReserve ? <><div className="finance-progress" role="progressbar" aria-label={`${f.name}: ${percent===null?'лимит не задан':`${percent}% списано`}`} aria-valuenow={width} aria-valuemin={0} aria-valuemax={100}><i style={{width:`${width}%`}}/></div><div className="finance-fund-details"><span>Факт <Money value={f.actual!}/>{percent!==null&&<span className="finance-fund-percent"> · {percent}%</span>}</span><span>План <Money value={f.plan}/></span></div></> : <div className="finance-fund-details"><span>План резерва</span><span>Факт не ведётся</span></div>}<div className="finance-fund-distribution"><span>{f.pct}% фонда</span><span>Аванс <Money value={f.advance}/> · Зарплата <Money value={f.salary}/></span></div></>
        return isReserve ? <article key={f.id} data-testid={`fund-card-${f.id}`} className={`finance-surface finance-fund-card fund-${f.color}`}>{content}</article> : <button key={f.id} type="button" data-testid={`fund-card-${f.id}`} onClick={()=>onNavigateTab(f.id)} className={`finance-surface finance-fund-card fund-${f.color} ${over?'fund-over':''}`}>{content}</button>
      })}
    </section>
    <section className="finance-surface" aria-label="Две фазы">
      <button type="button" className="finance-section-toggle" aria-expanded={showPhases} aria-controls="finance-phase-details" onClick={()=>setShowPhases(v=>!v)}><div className="min-w-0"><h3 className="text-base font-semibold">Две фазы</h3><div className="text-sm text-muted-foreground mt-1">Свободно по плану: аванс <Money value={calc.phase1Free}/> · зарплата <Money value={calc.phase2Free}/></div></div><ChevronDown className={cn("size-5 shrink-0 text-muted-foreground",showPhases&&"rotate-180")}/></button>
      <div id="finance-phase-details" data-testid="phase-details" hidden={!showPhases} className="finance-phase-grid">
        {phaseInfo.map(p=><article key={p.id} className="finance-phase-card"><div className="flex justify-between gap-2 items-start"><h4 className="font-semibold">{p.label}</h4><span className="text-xs text-muted-foreground">{p.date}</span></div><MoneyLine label="Доход · план" value={p.income} className="font-semibold"/><p className="text-xs text-muted-foreground">Доля дохода: {calc.totalInc>0?Math.round(p.income/calc.totalInc*100):0}%</p><MoneyLine label="Владелец" value={p.owner}/><MoneyLine label="Участник" value={p.partner}/>{p.extra!==0&&<MoneyLine label="Доп. доход" value={p.extra}/>}<div className="finance-divider"/><MoneyLine label="Обязательства и цели" value={p.deduction} className="font-semibold"/>{p.cc>0&&<MoneyLine label={calc.ccIsPaid?'Кредитная карта · погашена':'Кредитная карта · план'} value={p.cc}/>}<MoneyLine label={p.billName} value={p.bill}/><MoneyLine label={`Цели (${Math.round(p.ratio*100)}%)`} value={p.goal}/>{goalTransfers(p.id).map(t=><MoneyLine key={t.goal.id} label={`↳ ${t.goal.name}`} value={t.amount} className="finance-goal-transfer"/>)}<div className="finance-divider"/><MoneyLine label="Свободно · план" value={p.free} className="font-semibold"/>{p.deficit>0&&<MoneyLine label="Дефицит" value={p.deficit} className="finance-negative font-semibold"/>}<div className="finance-divider"/><h5 className="text-sm font-medium">Распределение ({calc.totalPct}%)</h5>{funds.map(f=><MoneyLine key={f.id} label={`${f.name} · ${f.pct}%`} value={p.id==='advance'?f.advance:f.salary}/>)}</article>)}
      </div>
    </section>
    <section aria-label="Финансовые цели" className="space-y-3">
      <div className="flex flex-wrap justify-between gap-3 items-start"><div className="min-w-0"><h3 className="text-base font-semibold flex items-center gap-2"><Target className="size-5 shrink-0"/> Финансовые цели</h3><p className="text-sm text-muted-foreground mt-1">Взнос в месяц <Money value={calc.totalMonthlyGoals}/> · аванс <Money value={calc.goalsAdvTotal}/> · зарплата <Money value={calc.goalsSalTotal}/></p></div><div className="flex flex-wrap gap-2">{hasSecretGoals&&<Button type="button" variant="outline" size="sm" onClick={()=>setShowSecretGoals(v=>!v)}>{showSecretGoals?<EyeOff className="size-4"/>:<Eye className="size-4"/>}{showSecretGoals?'Скрыть личные':'Показать личные'}</Button>}{isAdmin&&visibleGoals.length>0&&<Button type="button" variant="outline" size="sm" onClick={onOpenEditModal}>Настроить цели</Button>}</div></div>
      {visibleGoals.length===0 ? <div data-testid="goal-empty" className="finance-surface finance-goal-empty"><Target className="size-8 text-muted-foreground"/><div><h4 className="font-semibold">{hasSecretGoals&&!showSecretGoals?'Личные цели скрыты':'Целей пока нет'}</h4><p className="text-sm text-muted-foreground mt-1">{hasSecretGoals&&!showSecretGoals?'Покажите личные цели или настройте план.':'Добавьте цель и узнайте ежемесячный взнос.'}</p></div>{isAdmin&&<Button type="button" onClick={onOpenEditModal}><Plus className="size-4"/> Добавить цель</Button>}</div> : <div data-testid="goal-grid" className="finance-goal-grid">
        {visibleGoals.map(goal=>{
          const months=goal.months>0?goal.months:12, monthly=Math.round(goal.target/months), saved=goal.saved||0, left=Math.max(0,goal.target-saved), remainingMonths=monthly>0?Math.ceil(left/monthly):months, done=left<=0
          const pct=goal.target>0?Math.min(100,Math.round(saved/goal.target*100)):0
          let forecast='Цель достигнута'
          if(!done){const [y,m]=selectedMonth.split('-').map(Number);const date=new Date(y,m-1+remainingMonths,1);const text=date.toLocaleString('ru-RU',{month:'long',year:'numeric'});forecast=text.charAt(0).toUpperCase()+text.slice(1)+` (${remainingMonths} мес.)`}
          return <article data-testid="goal-card" key={goal.id} className="finance-surface finance-goal-card"><div className="finance-goal-heading"><GoalName name={goal.name}/><span className="finance-goal-percent" data-completed={done&&goal.target>0?"true":"false"}>{pct}%</span></div>{goal.isSecret&&<span className="finance-goal-private"><Lock className="size-3"/> Личная цель</span>}<div className="finance-goal-amounts"><div><span>Накоплено</span><Money value={saved}/></div><div><span>Цель</span><Money value={goal.target}/></div></div><div className="finance-progress goal-progress" role="progressbar" aria-label={`Цель ${goal.name}: ${pct}%`} aria-valuenow={clampPct(pct)} aria-valuemin={0} aria-valuemax={100}><i style={{width:`${clampPct(pct)}%`}}/></div><p className="text-sm text-muted-foreground"><Money value={monthly}/> / мес. · {months} мес.</p><div className="finance-goal-forecast"><Calendar className="size-4 shrink-0"/><span>Прогноз: <strong>{forecast}</strong></span></div><Button type="button" variant="outline" onClick={()=>onOpenDepositGoalModal(goal)} className="w-full mt-auto"><Plus className="size-4"/> Внести досрочно</Button></article>
        })}
      </div>}
    </section>
  </div>
}
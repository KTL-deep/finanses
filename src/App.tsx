import React, { useState, useEffect, useLayoutEffect, useCallback, useRef } from "react"
import {
  ChevronLeft,
  ChevronRight,
  Moon,
  Sun,
  KeyRound,
  Settings,
  LogOut,
  RefreshCw,
  LayoutDashboard,
  ShoppingCart,
  Heart,
  AlertOctagon,
  BarChart3,
  Sparkles,
} from "lucide-react"
import { motion, useReducedMotion } from "motion/react"
import { cn } from "@/lib/utils"

import { Dialog,DialogContent,DialogHeader,DialogTitle,DialogDescription,DialogFooter } from "@/components/ui/dialog"
import { Button } from "@/components/ui/button"
import { Badge } from "@/components/ui/badge"
import { Avatar, AvatarFallback } from "@/components/ui/avatar"
import { Tabs, TabsList, TabsTrigger, TabsContent } from "@/components/ui/tabs"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"

import { DashboardView } from "@/components/views/DashboardView"
import { GroceriesView } from "@/components/views/GroceriesView"
import { WantsView } from "@/components/views/WantsView"
import { UnplannedView } from "@/components/views/UnplannedView"
import { StatsView } from "@/components/views/StatsView"

import { EditPlanModal } from "@/components/modals/EditPlanModal"
import { TBankImportModal } from "@/components/modals/TBankImportModal"
import { StatsModal } from "@/components/modals/StatsModal"
import { UserProfileModal } from "@/components/modals/UserProfileModal"
import { MemoModal } from "@/components/modals/MemoModal"
import { LoginModal } from "@/components/modals/LoginModal"
import { DepositGoalModal } from "@/components/modals/DepositGoalModal"

import { checkAuth, getPlan, savePlan, logout, defaultState, syncSettings,runSync,checkUpdate,installUpdate,type AvailableUpdate } from "@/lib/api"
import { calculateFinance } from "@/lib/calculations"
import type { MonthlyPlanState, User, GoalItem } from "@/types/finance"

export default function App() {
  const [currentUser, setCurrentUser] = useState<User | null>(null)
  const [authChecked, setAuthChecked] = useState(false)

  // Current month (YYYY-MM)
  const today = new Date()
  const currentMonthKey = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, "0")}`
  const [selectedMonth, setSelectedMonth] = useState(currentMonthKey)

  // Financial plan state
  const [planState, setPlanState] = useState<MonthlyPlanState>(defaultState)
  const [syncStatus, setSyncStatus] = useState<"synced" | "saving" | "error">("synced")
  const [cloudLabel,setCloudLabel]=useState("Локально")
  const [loadedMonth,setLoadedMonth]=useState("")
  const [loadError,setLoadError]=useState("")
  const deferredReload=useRef(false)
  const [update,setUpdate]=useState<AvailableUpdate|null>(null)
  const [updateError,setUpdateError]=useState("")
  const [updateBusy,setUpdateBusy]=useState(false)
  const updateChecked=useRef(false), syncRunning=useRef(false), latestMonth=useRef(selectedMonth), saveCounter=useRef(0), sessionCounter=useRef(0), editTimer=useRef<ReturnType<typeof setTimeout>|null>(null)
  latestMonth.current=selectedMonth
  const alive=useRef(false)
  alive.current=!!currentUser

  // Active tab; swipe staging never edits or recreates visited forms.
  const [activeTab, setActiveTab] = useState<string>("overview")
  const [visitedTabs, setVisitedTabs] = useState<Set<string>>(() => new Set(["overview"]))
  const reduceMotion = useReducedMotion()
  type SwipeFrame = { from: string; to: string | null; offset: number; width: number; direction: 1 | -1; settling: boolean; restoreFocus: boolean }
  type SwipeStart = { x: number; y: number; tab: string; width: number; axis: "pending" | "horizontal"; restoreFocus: boolean }
  const swipeStart = useRef<SwipeStart | null>(null)
  const swipeFrame = useRef<SwipeFrame | null>(null)
  const [swipe, setSwipe] = useState<SwipeFrame | null>(null)
  const [swipeEnteredTab, setSwipeEnteredTab] = useState<string | null>(null)
  const swipeTimer = useRef<ReturnType<typeof setTimeout> | null>(null)
  const stageRef = useRef<HTMLDivElement>(null)
  const pendingPanelFocus = useRef<string | null>(null)
  const panelOrder = ["overview", "groceries", "wants", "unplanned", "stats"]
  const showSwipe = (frame: SwipeFrame | null) => { swipeFrame.current = frame; setSwipe(frame) }
  const clearSwipeTimer = () => { if (swipeTimer.current !== null) clearTimeout(swipeTimer.current); swipeTimer.current = null }
  const navigateTab = (tab: string, focusPanel = false) => {
    clearSwipeTimer(); swipeStart.current = null; showSwipe(null)
    pendingPanelFocus.current = focusPanel && tab !== activeTab ? tab : null
    if (tab !== activeTab) { setSwipeEnteredTab(null); setActiveTab(tab) }
  }
  const finishSwipe = (frame: SwipeFrame, commit: boolean) => {
    clearSwipeTimer()
    const old = document.querySelector('.finance-tab-panel[data-state="active"]')
    const done = () => {
      swipeTimer.current = null
      if (commit && frame.to) {
        // The arriving panel is still inert until React commits. Queue focus
        // for the layout effect, not a rAF that can run against the old DOM.
        const focused = document.activeElement
        pendingPanelFocus.current = frame.restoreFocus && (old?.contains(focused) || focused === document.body || focused === document.documentElement) ? frame.to : null
        setSwipeEnteredTab(frame.to) // no second fade after horizontal arrival
        setActiveTab(frame.to)
      }
      showSwipe(null)
    }
    if (reduceMotion) { done(); return }
    showSwipe({ ...frame, offset: commit ? -frame.direction * frame.width : 0, settling: true })
    swipeTimer.current = setTimeout(done, 200)
  }
  const onPanelTouchStart = (event: React.TouchEvent<HTMLElement>) => {
    swipeStart.current = null
    if (swipeFrame.current?.settling || event.touches.length !== 1 || document.querySelector('[role="dialog"][data-state="open"]')) return
    const touch = event.touches[0]
    if (touch.clientX < 24 || touch.clientX > window.innerWidth - 24) return
    const target = event.target
    const reserved = 'input,textarea,select,button,a,canvas,table,[contenteditable=true],[role="button"],[role="slider"],[role="dialog"],[role="textbox"],[data-no-tab-swipe],.drag-handle'
    if (!(target instanceof Element) || target.closest(reserved) || document.activeElement?.matches('input,textarea,select,[contenteditable=true]')) return
    for (let node: Element | null = target; node && node !== event.currentTarget; node = node.parentElement) {
      if (/^(auto|scroll)$/.test(getComputedStyle(node).overflowX)) return
    }
    const width = stageRef.current?.getBoundingClientRect().width ?? event.currentTarget.clientWidth
    if (width <= 0) return
    const old = stageRef.current?.querySelector('.finance-tab-panel[data-state="active"]')
    swipeStart.current = { x: touch.clientX, y: touch.clientY, tab: activeTab, width, axis: "pending", restoreFocus: !!old?.contains(document.activeElement) }
  }
  const cancelTouchSwipe = () => {
    swipeStart.current = null
    const frame = swipeFrame.current
    if (frame && !frame.settling) finishSwipe(frame, false)
  }
  const frameFor = (start: SwipeStart, dx: number): SwipeFrame => {
    const direction: 1 | -1 = dx < 0 ? 1 : -1
    const to = panelOrder[panelOrder.indexOf(start.tab) + direction] ?? null
    const offset = to ? Math.max(-start.width, Math.min(start.width, dx)) : Math.sign(dx) * Math.min(42, Math.abs(dx) * .22)
    return { from: start.tab, to, offset, width: start.width, direction, settling: false, restoreFocus: start.restoreFocus }
  }
  const onPanelTouchMove = (event: React.TouchEvent<HTMLElement>) => {
    const start = swipeStart.current
    if (!start) return
    if (event.touches.length !== 1) { cancelTouchSwipe(); return }
    const touch = event.touches[0], dx = touch.clientX - start.x, dy = Math.abs(touch.clientY - start.y)
    if (start.axis === "pending") {
      if (dy >= 14 && dy > Math.abs(dx)) { swipeStart.current = null; return }
      if (Math.abs(dx) < 12 || Math.abs(dx) < dy * 1.5) return
      start.axis = "horizontal"
    }
    // Native scrolling stays native; reserved scroll areas never enter drag state.
    if (!reduceMotion) showSwipe(frameFor(start, dx))
  }
  const onPanelTouchEnd = (event: React.TouchEvent<HTMLElement>) => {
    const start = swipeStart.current
    swipeStart.current = null
    const previous = swipeFrame.current
    if (!start || event.touches.length || event.changedTouches.length !== 1 || start.tab !== activeTab || document.querySelector('[role="dialog"][data-state="open"]')) {
      if (previous && !previous.settling) finishSwipe(previous, false)
      return
    }
    const touch = event.changedTouches[0], dx = touch.clientX - start.x, dy = Math.abs(touch.clientY - start.y)
    const frame = frameFor(start, dx)
    const commit = start.axis === "horizontal" && Math.abs(dx) >= 64 && Math.abs(dx) >= dy * 1.5 && !!frame.to
    if (!commit && !previous) return
    finishSwipe(commit ? (previous ? { ...frame, offset: previous.offset } : frame) : previous!, commit)
  }
  // Radix forceMount reuses the preview element rather than reliably invoking
  // our ref again. Synchronize inert from the actual committed tab state before
  // paint and before any focus attempt, including the preview-to-active handoff.
  useLayoutEffect(() => {
    for (const panel of stageRef.current?.querySelectorAll<HTMLDivElement>('.finance-tab-panel') ?? []) {
      const shouldBeInert = panel.dataset.state !== 'active' || panel.hidden
      if (panel.inert !== shouldBeInert) panel.inert = shouldBeInert
    }
  }, [activeTab, swipe, visitedTabs])
  useLayoutEffect(() => {
    if (pendingPanelFocus.current !== activeTab || swipe) return
    // Chromium can blur a previously inert preview after an apparently
    // successful focus(). Observe a bounded post-commit interval, not just
    // one animation frame. A timer also runs when rAF is throttled.
    let timer: ReturnType<typeof setTimeout> | null = null, attempts = 0
    const tryFocus = () => {
      if (pendingPanelFocus.current !== activeTab) return
      const panel = stageRef.current?.querySelector<HTMLElement>('.finance-tab-panel[data-state="active"]')
      const focused = document.activeElement
      if (focused && focused !== panel && focused !== document.body && focused !== document.documentElement && !focused.closest('.finance-tab-panel[hidden]')) {
        pendingPanelFocus.current = null; return // explicit control acquired focus
      }
      if (panel && !panel.hidden && !panel.inert && focused !== panel) {
        panel.focus({ preventScroll: true })
      }
      // Even if focus succeeded, recheck briefly in case Chromium defers blur.
      if (++attempts < 9) timer = setTimeout(tryFocus, 16)
      else pendingPanelFocus.current = null
    }
    tryFocus()
    return () => { if (timer !== null) clearTimeout(timer) }
  }, [activeTab, swipe])
  useEffect(() => {
    setVisitedTabs(previous => previous.has(activeTab) ? previous : new Set([...previous, activeTab]))
  }, [activeTab])
  useEffect(() => () => { if (swipeTimer.current !== null) clearTimeout(swipeTimer.current) }, [])
  const panelVisible = (tab: string) => activeTab === tab || swipe?.to === tab
  const panelMounted = (tab: string) => panelVisible(tab) || visitedTabs.has(tab)
  const panelProps = (tab: string) => {
    const preview = swipe?.to === tab && activeTab !== tab
    const current = swipe?.from === tab
    const translation = preview ? swipe!.offset + swipe!.direction * swipe!.width : current ? swipe!.offset : 0
    return {
      className: 'finance-tab-panel mt-0 focus-visible:outline-none',
      hidden: !panelVisible(tab),
      'aria-hidden': activeTab !== tab,
      'data-swipe-role': preview ? 'preview' : current ? 'current' : undefined,
      'data-swipe-entered': swipeEnteredTab === tab ? 'true' : undefined,
      style: current || preview ? { transform: `translate3d(${translation}px,0,0)` } : undefined,
    }
  }

  // Theme
  const [isDarkMode, setIsDarkMode] = useState(() => {
    return (
      localStorage.getItem("theme") === "dark" ||
      (!("theme" in localStorage) &&
        window.matchMedia("(prefers-color-scheme: dark)").matches)
    )
  })

  // Modals
  const [editPlanOpen, setEditPlanOpen] = useState(false)
  const [tbankImportOpen, setTbankImportOpen] = useState(false)
  const [statsOpen, setStatsOpen] = useState(false)
  const [profileOpen, setProfileOpen] = useState(false)
  const [memoOpen, setMemoOpen] = useState(false)
  const [depositGoal, setDepositGoal] = useState<GoalItem | null>(null)

  // Dark mode effect
  useEffect(() => {
    if (isDarkMode) {
      document.documentElement.classList.add("dark")
      localStorage.setItem("theme", "dark")
    } else {
      document.documentElement.classList.remove("dark")
      localStorage.setItem("theme", "light")
    }
  }, [isDarkMode])

  // Initial Auth Check
  useEffect(() => {
    checkAuth().then((res) => {
      if (res.authenticated && res.user) {
        setCurrentUser(res.user)
      }
      setAuthChecked(true)
    }).catch(()=>setAuthChecked(true))
  }, [])

  // Local storage is authoritative. Never replace a failed read by a template.
  const loadMonthData = useCallback(async (month: string) => {
    const epoch=sessionCounter.current, revision=saveCounter.current
    setSyncStatus("saving");setLoadError("")
    try {const {state}=await getPlan(month);if(alive.current&&epoch===sessionCounter.current&&month===latestMonth.current&&revision===saveCounter.current){setPlanState(state);setLoadedMonth(month);setSyncStatus("synced")}}
    catch(e){setSyncStatus("error");setLoadError(String(e));setCloudLabel("Ошибка чтения")}
  },[])
  useEffect(()=>{if(currentUser)void loadMonthData(selectedMonth)},[currentUser,selectedMonth,loadMonthData])
  const performSync=useCallback(async()=>{
    if(!alive.current||syncRunning.current)return
    syncRunning.current=true;const epoch=sessionCounter.current
    try{const settings=await syncSettings();if(!settings.config){setCloudLabel("Локально");return}if(!settings.config.automatic){setCloudLabel(settings.pending?`Ожидает: ${settings.pending}`:"Локально");return}
      setCloudLabel("Синхронизация…");const r=await runSync();if(!alive.current||epoch!==sessionCounter.current)return;setCloudLabel(r.conflicts?`Конфликты: ${r.conflicts}`:r.pending?`Ожидает: ${r.pending}`:"Синхронизировано");if(r.received>0){if(document.querySelector('[role="dialog"][data-state="open"]')||document.activeElement?.matches("input,textarea,[contenteditable=true]")){deferredReload.current=true;setCloudLabel("Новые данные · после редактирования")}else void loadMonthData(latestMonth.current)}
    }catch{if(alive.current&&epoch===sessionCounter.current)setCloudLabel("Офлайн · изменения сохранены")}
    finally{syncRunning.current=false}
  },[loadMonthData])
  useEffect(()=>{if(!currentUser)return; const timer=setTimeout(()=>void performSync(),700);const resume=()=>{if(document.visibilityState==="visible")void performSync()};window.addEventListener("online",resume);document.addEventListener("visibilitychange",resume);return()=>{clearTimeout(timer);window.removeEventListener("online",resume);document.removeEventListener("visibilitychange",resume);if(editTimer.current)clearTimeout(editTimer.current)}},[currentUser,performSync])
  useEffect(()=>{if(!currentUser)return;const t=setInterval(()=>{if(deferredReload.current&&!document.querySelector('[role="dialog"][data-state="open"]')&&!document.activeElement?.matches("input,textarea,[contenteditable=true]")){deferredReload.current=false;void loadMonthData(latestMonth.current)}},700);return()=>clearInterval(t)},[currentUser,loadMonthData])
  useEffect(()=>{if(!currentUser||updateChecked.current)return;const timer=setTimeout(()=>{if(updateChecked.current)return;updateChecked.current=true;checkUpdate().then(setUpdate).catch(()=>{})},5000);return()=>clearTimeout(timer)},[currentUser])
  async function handleStateUpdate(newState: MonthlyPlanState) {
    const month=selectedMonth,revision=++saveCounter.current,epoch=sessionCounter.current;setPlanState(newState);setSyncStatus("saving")
    const res=await savePlan(month,newState);if(!alive.current||epoch!==sessionCounter.current)return
    if(res.success){if(revision===saveCounter.current&&month===latestMonth.current){if(res.state)setPlanState(res.state);setSyncStatus("synced")}if(res.conflicts)setCloudLabel(`Конфликты: ${res.conflicts}`);else setCloudLabel("Сохранено локально");if(editTimer.current)clearTimeout(editTimer.current);editTimer.current=setTimeout(()=>void performSync(),900)}
    else{setSyncStatus("error");setCloudLabel("Не удалось сохранить · повторите изменение")}
  }
  function locked(){sessionCounter.current++;alive.current=false;setCurrentUser(null);setPlanState(defaultState);setLoadedMonth("");setCloudLabel("Локально");setProfileOpen(false);setEditPlanOpen(false);setTbankImportOpen(false);setStatsOpen(false);setMemoOpen(false);setDepositGoal(null)}
  function refresh(){void loadMonthData(latestMonth.current);void performSync()}

  // Handle Quick Goal Deposit
  async function handleDepositGoal(goalId: string | number, amount: number) {
    const updatedGoals = (planState.goals || []).map((g) => {
      if (String(g.id) === String(goalId)) {
        return {
          ...g,
          saved: (g.saved || 0) + amount,
        }
      }
      return g
    })
    await handleStateUpdate({ ...planState, goals: updatedGoals })
  }

  // Month navigation
  function handlePrevMonth() {
    const [y, m] = selectedMonth.split("-").map(Number)
    const prev = new Date(y, m - 2, 1)
    const nextKey = `${prev.getFullYear()}-${String(prev.getMonth() + 1).padStart(2, "0")}`
    setSelectedMonth(nextKey)
  }

  function handleNextMonth() {
    const [y, m] = selectedMonth.split("-").map(Number)
    const next = new Date(y, m, 1)
    const nextKey = `${next.getFullYear()}-${String(next.getMonth() + 1).padStart(2, "0")}`
    setSelectedMonth(nextKey)
  }

  function formatMonthTitle(monthStr: string) {
    const [y, m] = monthStr.split("-").map(Number)
    const d = new Date(y, m - 1, 1)
    return d.toLocaleDateString("ru-RU", { month: "long", year: "numeric" })
  }

  const calc = calculateFinance(planState)

  if (!authChecked) {
    return (
      <div className="flex h-screen w-screen items-center justify-center bg-background">
        <div className="flex items-center gap-3 text-sm text-muted-foreground">
          <RefreshCw className="size-5 animate-spin text-primary" />
          Загрузка финансовой системы...
        </div>
      </div>
    )
  }

  if(!currentUser)return <LoginModal open onSuccess={setCurrentUser}/>
  if(loadedMonth!==selectedMonth)return <main className="min-h-[100dvh] flex flex-col gap-3 justify-center items-center p-4 text-sm bg-background">{loadError?<><p role="alert" className="text-destructive">{loadError}</p><Button onClick={()=>void loadMonthData(selectedMonth)}>Повторить</Button><Button variant="outline" onClick={async()=>{await logout();locked()}}>Закрыть хранилище</Button></>:<p className="text-muted-foreground">Загрузка месяца…</p>}</main>
  return (
    <div className="min-h-[100dvh] bg-background text-foreground flex flex-col font-sans selection:bg-primary/10">
      {/* Top Header Navigation */}
      <header className="sticky top-0 z-40 glass-nav border-b border-border/70 safe-top transition-colors">
        <div className="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-2 gap-y-1 px-3 pb-2 sm:flex sm:h-16 sm:px-4 sm:pb-0 md:px-8 max-w-7xl mx-auto justify-between">
          {/* Left: Brand */}
          <div className="flex min-w-0 items-center gap-2.5 sm:gap-3">
            <div className="size-8 rounded-xl bg-foreground text-background flex items-center justify-center font-bold text-xs tracking-tight shadow-soft shrink-0">
              TL
            </div>
            <div className="flex min-w-0 flex-col">
              <span className="font-bold text-xs sm:text-sm tracking-tight leading-tight flex items-center gap-1.5">
                Финансовая Архитектура
                <span className="hidden xl:inline-block size-1.5 rounded-full bg-emerald-500" />
              </span>
              <span className="text-[10px] text-muted-foreground hidden sm:inline leading-none font-medium">
                Finanses
              </span>
            </div>

            {/* Sync status */}
            <div className="hidden lg:flex items-center gap-1.5 text-xs text-muted-foreground ml-2 px-2 py-0.5 rounded-full bg-muted/50 border border-border/50">
              <span
                className={cn(
                  "size-2 rounded-full",
                  syncStatus === "synced"
                    ? "bg-emerald-500 shadow-[0_0_8px_rgba(16,185,129,0.5)]"
                    : syncStatus === "saving"
                      ? "bg-amber-500 animate-pulse"
                      : "bg-destructive"
                )}
              />
              <span className="text-[10.5px] font-medium">
                {syncStatus === "synced" ? cloudLabel : syncStatus === "saving" ? "Сохранение..." : "Ошибка сохранения"}
              </span>
            </div>
          </div>

          {/* Center: Month Selector with Double-Bezel touch */}
          <div className="col-span-2 row-start-2 justify-self-center flex items-center gap-1 border border-border/80 rounded-full px-1 py-0.5 bg-card/80 shadow-xs shrink-0">
            <Button
              variant="ghost"
              size="icon-xs"
              onClick={handlePrevMonth}
              className="h-7 w-7 rounded-full hover:bg-muted text-muted-foreground hover:text-foreground"
              aria-label="Предыдущий месяц"
            >
              <ChevronLeft className="size-3.5" />
            </Button>
            <span className="font-semibold text-[11px] sm:text-xs px-2 text-center min-w-24 sm:min-w-28 uppercase tracking-wider font-mono">
              {formatMonthTitle(selectedMonth)}
            </span>
            <Button
              variant="ghost"
              size="icon-xs"
              onClick={handleNextMonth}
              className="h-7 w-7 rounded-full hover:bg-muted text-muted-foreground hover:text-foreground"
              aria-label="Следующий месяц"
            >
              <ChevronRight className="size-3.5" />
            </Button>
          </div>

          {/* Right: Theme Toggle & User Nav */}
          <div className="col-start-2 row-start-1 justify-self-end flex shrink-0 items-center gap-1.5 sm:gap-2">
            <Button
              variant="ghost"
              size="icon-sm"
              onClick={() => setIsDarkMode(!isDarkMode)}
              className="size-9 rounded-xl border border-border/50 bg-background/50 text-muted-foreground hover:text-foreground"
              title="Переключить тему"
              aria-label="Переключить тему"
            >
              {isDarkMode ? <Sun className="size-4 text-amber-400" /> : <Moon className="size-4" />}
            </Button>

            {currentUser && (
              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <Button variant="ghost" className="relative size-9 rounded-full p-0">
                    <Avatar className="size-9 border border-border/80 shadow-xs">
                      <AvatarFallback className="font-bold text-xs bg-muted text-foreground">
                        {currentUser.name.slice(0, 1)}
                      </AvatarFallback>
                    </Avatar>
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end" className="w-56 rounded-2xl glass-card p-1.5 shadow-glass">
                  <DropdownMenuLabel className="font-normal px-2 py-1.5">
                    <div className="flex flex-col space-y-1">
                      <p className="text-sm font-semibold leading-none">{currentUser.name}</p>
                      <p className="text-xs leading-none text-muted-foreground">
                        @{currentUser.username}
                      </p>
                    </div>
                  </DropdownMenuLabel>
                  <DropdownMenuSeparator className="my-1" />
                  <DropdownMenuItem onClick={() => setProfileOpen(true)} className="rounded-lg cursor-pointer">
                    <KeyRound className="mr-2 h-4 w-4 text-muted-foreground" />
                    <span>Профиль и синхронизация</span>
                  </DropdownMenuItem>
                  {currentUser.username.toLowerCase() === "owner" && (
                    <DropdownMenuItem onClick={() => setEditPlanOpen(true)} className="rounded-lg cursor-pointer">
                      <Settings className="mr-2 h-4 w-4 text-muted-foreground" />
                      <span>Настройки плана</span>
                    </DropdownMenuItem>
                  )}
                  <DropdownMenuSeparator className="my-1" />
                  <DropdownMenuItem
                    onClick={async () => {
                      await logout()
                      locked()
                    }}
                    className="text-destructive focus:text-destructive rounded-lg cursor-pointer"
                  >
                    <LogOut className="mr-2 h-4 w-4" />
                    <span>Заблокировать</span>
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>
            )}
          </div>
        </div>
      </header>

      {/* Main Container */}
      <main onTouchStart={onPanelTouchStart} onTouchMove={onPanelTouchMove} onTouchEnd={onPanelTouchEnd} onTouchCancel={cancelTouchSwipe} className="flex-1 space-y-6 p-3.5 sm:p-5 md:p-8 max-w-7xl mx-auto w-full pb-28 md:pb-12">
        <Tabs value={activeTab} onValueChange={navigateTab} className="space-y-6">
          {/* Desktop Navigation Tabs */}
          <div className="hidden md:flex items-center justify-between">
            <TabsList className="bg-muted/50 border border-border/60 p-1.5 rounded-2xl flex items-center gap-1 shadow-xs">
              <TabsTrigger
                value="overview"
                className="finance-tab-trigger rounded-xl text-xs sm:text-sm px-3.5 py-1.5 data-[state=active]:bg-card data-[state=active]:shadow-soft font-medium flex items-center gap-2 transition-all"
              >
                <LayoutDashboard className="size-4" />
                Обзор
              </TabsTrigger>
              <TabsTrigger
                value="groceries"
                className="finance-tab-trigger rounded-xl text-xs sm:text-sm px-3.5 py-1.5 data-[state=active]:bg-card data-[state=active]:shadow-soft font-medium flex items-center gap-2 transition-all"
              >
                <ShoppingCart className="size-4" />
                Продукты ({calc.pG}%)
                <Badge variant="secondary" className="px-1.5 py-0 text-[10px] font-mono rounded-md">
                  {(planState.groceries || []).length}
                </Badge>
              </TabsTrigger>
              <TabsTrigger
                value="wants"
                className="finance-tab-trigger rounded-xl text-xs sm:text-sm px-3.5 py-1.5 data-[state=active]:bg-card data-[state=active]:shadow-soft font-medium flex items-center gap-2 transition-all"
              >
                <Heart className="size-4" />
                Хотелки ({calc.pW}%)
                <Badge variant="secondary" className="px-1.5 py-0 text-[10px] font-mono rounded-md">
                  {(planState.wants || []).length}
                </Badge>
              </TabsTrigger>
              <TabsTrigger
                value="unplanned"
                className="finance-tab-trigger rounded-xl text-xs sm:text-sm px-3.5 py-1.5 data-[state=active]:bg-card data-[state=active]:shadow-soft font-medium flex items-center gap-2 transition-all"
              >
                <AlertOctagon className="size-4" />
                Внеплановые ({calc.pU}%)
                <Badge variant="secondary" className="px-1.5 py-0 text-[10px] font-mono rounded-md">
                  {(planState.unplanned || []).length}
                </Badge>
              </TabsTrigger>
              <TabsTrigger
                value="stats"
                className="finance-tab-trigger rounded-xl text-xs sm:text-sm px-3.5 py-1.5 data-[state=active]:bg-card data-[state=active]:shadow-soft font-medium flex items-center gap-2 transition-all"
              >
                <BarChart3 className="size-4" />
                Статистика
              </TabsTrigger>
            </TabsList>
          </div>

          {/* Keep visited panels mounted. Only a swipe previews an adjacent panel. */}
          <div className="finance-tab-stage" ref={stageRef} data-swipe={swipe ? (swipe.settling ? 'settling' : 'dragging') : undefined} data-swipe-restore-focus={swipe ? String(swipe.restoreFocus) : undefined}>
            {panelMounted("overview") && (
              <TabsContent key="overview" value="overview" {...panelProps("overview")} forceMount>
                  <DashboardView
                    state={planState}
                    selectedMonth={selectedMonth}
                    currentUser={currentUser}
                    onUpdateState={handleStateUpdate}
                    onOpenEditModal={() => setEditPlanOpen(true)}
                    onOpenStatsModal={() => setStatsOpen(true)}
                    onOpenTBankModal={() => setTbankImportOpen(true)}
                    onOpenMemoModal={() => setMemoOpen(true)}
                    onOpenDepositGoalModal={(g) => setDepositGoal(g)}
                    onNavigateTab={(tab) => navigateTab(tab, true)}
                  />
              </TabsContent>
            )}

            {panelMounted("groceries") && (
              <TabsContent key="groceries" value="groceries" {...panelProps("groceries")} forceMount>
                  <GroceriesView state={planState} onUpdateState={handleStateUpdate} />
              </TabsContent>
            )}

            {panelMounted("wants") && (
              <TabsContent key="wants" value="wants" {...panelProps("wants")} forceMount>
                  <WantsView
                    state={planState}
                    currentUser={currentUser}
                    onUpdateState={handleStateUpdate}
                  />
              </TabsContent>
            )}

            {panelMounted("unplanned") && (
              <TabsContent key="unplanned" value="unplanned" {...panelProps("unplanned")} forceMount>
                  <UnplannedView state={planState} onUpdateState={handleStateUpdate} />
              </TabsContent>
            )}

            {panelMounted("stats") && (
              <TabsContent key="stats" value="stats" {...panelProps("stats")} forceMount>
                  <StatsView state={planState} selectedMonth={selectedMonth} />
              </TabsContent>
            )}

          </div>
        </Tabs>
      </main>

      {/* Mobile Native Bottom Navigation Dock */}
      <nav className="finance-mobile-nav md:hidden fixed bottom-0 inset-x-0 z-40 glass-nav border-t border-border/70 pb-[max(env(safe-area-inset-bottom,0px),10px)] pt-2 px-3 shadow-glass">
        <div className="grid grid-cols-5 gap-1 max-w-md mx-auto">
          {[
            { id: "overview", label: "Обзор", icon: LayoutDashboard },
            { id: "groceries", label: "Еда", icon: ShoppingCart, count: (planState.groceries || []).length },
            { id: "wants", label: "Хотелки", icon: Heart, count: (planState.wants || []).length },
            { id: "unplanned", label: "Внеплан", icon: AlertOctagon, count: (planState.unplanned || []).length },
            { id: "stats", label: "Статы", icon: BarChart3 },
          ].map((tab) => {
            const Icon = tab.icon
            const isActive = activeTab === tab.id
            return (
              <button
                key={tab.id}
                type="button"
                onClick={() => navigateTab(tab.id)}
                className={cn(
                  "flex flex-col items-center justify-center py-1 px-1 rounded-xl transition-all duration-150 active:scale-95 relative",
                  isActive
                    ? "text-primary font-bold"
                    : "text-muted-foreground hover:text-foreground"
                )}
                aria-label={tab.label}
                aria-current={isActive ? "page" : undefined}
              >
                {isActive && (
                  <motion.div
                    layoutId="mobile-nav-active-pill"
                    className="absolute bottom-0 left-1/4 right-1/4 h-0.5 bg-primary rounded-full"
                    transition={{ duration: reduceMotion ? 0 : 0.18, ease: [0.23, 1, 0.32, 1] }}
                  />
                )}
                <div className="relative">
                  <Icon className={cn("size-5 transition-transform", isActive && "scale-110")} />
                  {tab.count !== undefined && tab.count > 0 && (
                    <span className="absolute -top-1 -right-2.5 min-w-3.5 h-3.5 px-0.5 rounded-full bg-primary text-primary-foreground text-[9px] font-mono font-bold flex items-center justify-center leading-none shadow-xs">
                      {tab.count}
                    </span>
                  )}
                </div>
                <span className="text-[10.5px] mt-1 tracking-tight leading-none z-10">{tab.label}</span>
              </button>
            )
          })}
        </div>
      </nav>

      {/* Footer */}
      <footer className="hidden md:block border-t border-border/60 py-6 md:px-8 max-w-7xl mx-auto w-full text-xs text-muted-foreground">
        <div className="flex flex-col sm:flex-row items-center justify-between gap-4 px-4">
          <p className="font-medium">Finanses · Семейная Финансовая Архитектура</p>
          <p className="text-[11px] font-mono">Двухфазный денежный поток · SQLite Data Engine</p>
        </div>
      </footer>

      {/* Modals */}
      <EditPlanModal
        open={editPlanOpen}
        onOpenChange={setEditPlanOpen}
        state={planState}
        onSave={handleStateUpdate}
      />

      <TBankImportModal
        open={tbankImportOpen}
        onOpenChange={setTbankImportOpen}
        state={planState}
        onImport={handleStateUpdate}
        author={currentUser.username}
      />

      <StatsModal open={statsOpen} onOpenChange={setStatsOpen} />

      <UserProfileModal
        open={profileOpen}
        onOpenChange={setProfileOpen}
        user={currentUser}
        onLogout={locked}
        onDataChanged={refresh}
      />

      <MemoModal
        open={memoOpen}
        onOpenChange={setMemoOpen}
        state={planState}
        onSave={handleStateUpdate}
      />

      <DepositGoalModal
        open={Boolean(depositGoal)}
        onOpenChange={(open) => !open && setDepositGoal(null)}
        goal={depositGoal}
        selectedMonth={selectedMonth}
        onDeposit={handleDepositGoal}
      />

      <Dialog open={!!update} onOpenChange={v=>{if(!v&&!updateBusy)setUpdate(null)}}><DialogContent className="sm:max-w-sm"><DialogHeader><DialogTitle>Доступно обновление</DialogTitle><DialogDescription>Finanses {update?.version}</DialogDescription></DialogHeader><p className="text-sm text-muted-foreground whitespace-pre-wrap max-h-[35vh] overflow-y-auto">{update?.notes || "Новая версия приложения"}</p>{updateError&&<p className="text-xs text-destructive">{updateError}</p>}<DialogFooter className="grid grid-cols-2 gap-2"><Button variant="outline" disabled={updateBusy} onClick={()=>setUpdate(null)}>Позже</Button><Button disabled={updateBusy} onClick={async()=>{if(!update)return;setUpdateBusy(true);setUpdateError("");try{await installUpdate(update.token);setUpdate(null)}catch(e){setUpdateError(String(e))}finally{setUpdateBusy(false)}}}>{updateBusy?"Загрузка…":"Обновить"}</Button></DialogFooter></DialogContent></Dialog>
    </div>
  )
}


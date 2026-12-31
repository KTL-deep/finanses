import { useEffect,useState } from "react"
import { Lock,FolderLock,KeyRound } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { Card,CardContent,CardHeader,CardTitle } from "@/components/ui/card"
import { profileStatus,setupProfile,unlockProfile,recoverProfile,restoreVault, type Role } from "@/lib/api"
import type { User } from "@/types/finance"
export function LoginModal({open,onSuccess}:{open:boolean,onSuccess:(user:User)=>void}){
 const [exists,setExists]=useState<boolean|null>(null),[name,setName]=useState(""),[role,setRole]=useState<Role>("owner"),[password,setPassword]=useState(""),[recovery,setRecovery]=useState(""),[mode,setMode]=useState<"normal"|"recover"|"restore">("normal"),[backup,setBackup]=useState<File|null>(null),[error,setError]=useState(""),[busy,setBusy]=useState(false),[created,setCreated]=useState<{user:User,recovery:string}|null>(null)
 useEffect(()=>{if(open)profileStatus().then(r=>setExists(r.exists)).catch(e=>setError(String(e)))},[open])
 if(!open)return null
 async function submit(){setBusy(true);setError("");try{if(mode==="recover"){onSuccess(await recoverProfile(recovery,password))}else if(mode==="restore"){if(!backup)throw Error("Выберите резервную копию");onSuccess(await restoreVault(await backup.text(),password))}else if(exists){onSuccess(await unlockProfile(password))}else{setCreated(await setupProfile(name,role,password));setExists(true)}setPassword("");setRecovery("")}catch(e){setError(String(e))}finally{setBusy(false)}}
 return <main className="min-h-[100dvh] flex items-center justify-center bg-background p-4"><Card className="w-full max-w-sm border-border/70 shadow-lg"><CardHeader className="text-center items-center"><div className="p-3 bg-primary/10 text-primary rounded-2xl"><Lock className="size-6"/></div><CardTitle>Finanses</CardTitle><p className="text-xs text-muted-foreground">Финансы хранятся на устройстве в зашифрованном виде</p></CardHeader><CardContent className="space-y-3">
 {created?<><div className="text-sm font-semibold flex items-center gap-2"><KeyRound className="size-4"/> Ключ восстановления</div><p className="text-xs text-muted-foreground">Сохраните этот ключ отдельно от устройства. Он открывает локальное хранилище, если пароль потерян. Не отправляйте его другим людям.</p><div className="select-text break-all rounded-lg border p-3 font-mono text-xs">{created.recovery}</div><Button variant="secondary" className="w-full" onClick={()=>navigator.clipboard.writeText(created.recovery).catch(()=>{})}>Скопировать ключ</Button><Button className="w-full" onClick={()=>{const u=created.user;setCreated(null);onSuccess(u)}}>Ключ сохранён, продолжить</Button></>:<>
 {exists===null?<p className="text-xs text-muted-foreground">Проверка хранилища…</p>:<>
 {!exists&&mode==="normal"&&<><Label>Ваше имя</Label><Input autoComplete="off" value={name} onChange={e=>setName(e.target.value)}/><Label>Роль</Label><div className="grid grid-cols-2 gap-2"><Button variant={role==="owner"?"default":"outline"} onClick={()=>setRole("owner")}>Владелец</Button><Button variant={role==="partner"?"default":"outline"} onClick={()=>setRole("partner")}>Участник</Button></div><p className="text-[11px] text-muted-foreground">Владелец управляет планом, участник редактирует общие расходы. Для совместной работы позже подключите Nextcloud.</p></>}
 {mode==="restore"&&<><Label>Зашифрованная резервная копия</Label><Input type="file" accept=".finsafe,application/json" onChange={e=>setBackup(e.target.files?.[0]??null)}/></>}
 {mode==="recover"&&<><Label>Ключ восстановления</Label><Input type="password" autoComplete="off" value={recovery} onChange={e=>setRecovery(e.target.value)}/></>}
 <Label>{!exists||mode==="recover"?"Пароль хранилища (не менее 12 символов)":"Пароль"}</Label><Input type="password" value={password} autoComplete={exists&&mode==="normal"?"current-password":"new-password"} onChange={e=>setPassword(e.target.value)} onKeyDown={e=>{if(e.key==="Enter"&&!busy)void submit()}}/>
 {error&&<p role="alert" className="text-xs text-destructive">{error}</p>}
 <Button disabled={busy||!password} onClick={()=>void submit()} className="w-full">{busy?"Открываю…":mode==="recover"?"Восстановить доступ":mode==="restore"?"Восстановить копию":exists?"Открыть":"Создать хранилище"}</Button>
 {mode!=="normal"?<Button variant="ghost" className="w-full text-xs" onClick={()=>{setMode("normal");setError("")}}>Назад</Button>:exists?<Button variant="ghost" className="w-full text-xs" onClick={()=>{setMode("recover");setError("")}}>Забыли пароль?</Button>:<Button variant="ghost" className="w-full text-xs" onClick={()=>setMode("restore")}><FolderLock className="size-3.5 mr-1"/> Восстановить резервную копию</Button>}
 </>}
 </>}
 </CardContent></Card></main>
}

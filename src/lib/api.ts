import { invoke } from "@tauri-apps/api/core"
import type { MonthlyPlanState, MonthRecord, User } from "@/types/finance"
export type Role = "owner" | "partner"
export interface SyncConfig { base:string; username:string; password:string; shared:string; plan:string; private:string; family_key:string; private_key:string; automatic:boolean }
export interface SyncState {config: (Omit<SyncConfig,"password"|"family_key"|"private_key"> & {configured:boolean}) | null;role:Role;pending:number;conflicts:number;lastSync:number|null;busy:boolean}
export interface Conflict {id:string;address:{scope:string;month:string;section:string;id:string};current:unknown;incoming:unknown}
export const defaultGroceriesTemplate:MonthlyPlanState['groceries'] = []
export const defaultState:MonthlyPlanState = {
 incomes:{tAdv:0,tSal:0,lAdv:0,lSal:0,extraAdv:0,extraSal:0},fixed:{comm:0,rent:0},creditCard:{amount:0,phase:"salary",isPaid:false,paidDate:""},distPct:{groc:55,wants:20,unplan:10,save:15},goals:[],groceries:[],wants:[],unplanned:[],memos:"",groceryTags:[],wantsTags:[]
}
const cache=new Map<string,MonthlyPlanState>(); let queue:Promise<unknown>=Promise.resolve();
const copy=<T>(v:T):T=>structuredClone(v)
export const profileStatus=()=>invoke<{exists:boolean,user:User|null}>("profile_status")
export const setupProfile=(name:string,role:Role,password:string)=>invoke<{user:User,recovery:string}>("setup_profile",{name,role,password})
export const unlockProfile=(password:string)=>invoke<User>("unlock_profile",{password})
export const recoverProfile=(recovery:string,password:string)=>invoke<User>("recover_profile",{recovery,password})
export const restoreVault=(backup:string,password:string)=>invoke<User>("restore_vault",{backup,password})
export async function checkAuth(){const r=await profileStatus();return {authenticated:!!r.user,user:r.user??undefined}}
export async function logout(){await queue.catch(()=>{});await invoke("lock_profile");cache.clear()}
export async function changePassword(currentPassword:string,newPassword:string):Promise<{success:boolean;error?:string}>{try {await invoke("change_password",{old:currentPassword,new:newPassword});return {success:true}}catch(e){return {success:false,error:String(e)}}}
export async function getPlan(month:string):Promise<{state:MonthlyPlanState;updatedAt?:string;notFound?:boolean}>{await queue.catch(()=>{});const state=await invoke<MonthlyPlanState>("read_plan",{month});cache.set(month,copy(state));return {state}}
export async function savePlan(month:string,state:MonthlyPlanState):Promise<{success:boolean;state?:MonthlyPlanState;conflicts?:number;error?:string}> {
 const base=copy(cache.get(month)??defaultState), next=copy(state);cache.set(month,next)
 const job=queue.catch(()=>{}).then(async()=>{try{const r=await invoke<{state:MonthlyPlanState,conflicts:number}>("write_plan",{month,base,next});if(cache.get(month)===next)cache.set(month,copy(r.state));return {success:true,state:r.state,conflicts:r.conflicts}}catch(e){if(cache.get(month)===next)cache.set(month,base);return {success:false,error:String(e)}}});queue=job;return job
}
export async function getStats():Promise<MonthRecord[]>{await queue.catch(()=>{});return invoke<MonthRecord[]>("read_stats")}
export const syncSettings=()=>invoke<SyncState>("sync_settings")
export const configureSync=(config:SyncConfig)=>invoke<void>("configure_sync",{config})
export async function runSync(){await queue.catch(()=>{});return invoke<{uploaded:number;received:number;conflicts:number;pending:number}>("run_sync")}
export const generateKey=()=>invoke<string>("generate_key")
export const getConflicts=()=>invoke<Conflict[]>("get_conflicts")
export const resolveConflict=(id:string,incoming:boolean)=>invoke<void>("resolve_conflict",{id,incoming})
export async function importLegacy(file:File){if(file.size>25*1024*1024)throw Error("Файл слишком большой");return invoke<{added:number;unchanged:number;conflicts:number}>("import_legacy",{bytes:Array.from(new Uint8Array(await file.arrayBuffer()))})}
export const backupVault=()=>invoke<string>("backup_vault")
export interface AvailableUpdate{token:string;version:string;notes:string}
export const checkUpdate=()=>invoke<AvailableUpdate|null>("check_update")
export async function installUpdate(token:string){await queue.catch(()=>{});return invoke<void>("install_update",{token})}

import React, { useState } from "react"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogFooter,
} from "@/components/ui/dialog"
import { Button } from "@/components/ui/button"
import { Textarea } from "@/components/ui/textarea"
import { Badge } from "@/components/ui/badge"
import { Checkbox } from "@/components/ui/checkbox"
import { FileSpreadsheet, UploadCloud, Check } from "lucide-react"
import { AnimatedButton } from "@/components/corr/animated-buttons"
import type { GroceryItem, WantItem, UnplannedItem, MonthlyPlanState } from "@/types/finance"

import { parseBank, type ParsedTransaction } from "@/lib/bank-import"

interface TBankImportModalProps {
  open: boolean
  onOpenChange: (open: boolean) => void
  state: MonthlyPlanState
  author?: string
  onImport: (newState: MonthlyPlanState) => Promise<void>
}

export function TBankImportModal({
  open,
  onOpenChange,
  state,
  author,
  onImport,
}: TBankImportModalProps) {
  const [csvText, setCsvText] = useState("")
  const [parsedItems, setParsedItems] = useState<ParsedTransaction[]>([])
  const [step, setStep] = useState<"input" | "preview">("input")

  const [notice,setNotice]=useState("")
  async function parseCSV(text: string) {
    try{const r=await parseBank(text);const existing=new Set([...state.groceries,...state.wants,...state.unplanned].map(i=>String(i.id)));const fresh=r.items.filter(i=>!existing.has(i.id));setParsedItems(fresh);setNotice(`Пропущено строк: ${r.skipped}; уже импортировано: ${r.items.length-fresh.length}`);if(fresh.length)setStep("preview")}
    catch(e){setNotice(String(e))}
  }

  function handleFileUpload(e: React.ChangeEvent<HTMLInputElement>) {
    const file = e.target.files?.[0]
    if (!file) return
    const reader = new FileReader()
    reader.onload = (event) => {
      const text = event.target?.result as string
      setCsvText(text)
      parseCSV(text)
    }
    reader.readAsText(file)
  }

  async function handleConfirmImport() {
    const existing=new Set([...state.groceries,...state.wants,...state.unplanned].map(i=>String(i.id)));
    const selected = parsedItems.filter((i) => i.selected&&!existing.has(i.id))

    const newGroceries: GroceryItem[] = [
      ...selected
        .filter((i) => i.category === "groceries")
        .map((i) => ({
          id: i.id,
          name: i.name,
          amount: i.amount,
          date: i.date,
          done: true,
        })),
      ...(state.groceries || []),
    ]

    const newWants: WantItem[] = [
      ...selected
        .filter((i) => i.category === "wants")
        .map((i) => ({
          id: i.id,
          name: i.name,
          amount: i.amount,
          date: i.date,
          done: true,
          category: "Импорт",
          author: author || "owner",
        })),
      ...(state.wants || []),
    ]

    const newUnplanned: UnplannedItem[] = [
      ...selected
        .filter((i) => i.category === "unplanned")
        .map((i) => ({
          id: i.id,
          name: i.name,
          amount: i.amount,
          date: i.date,
          reason: "Импорт Т-Банк",
        })),
      ...(state.unplanned || []),
    ]

    const updatedState: MonthlyPlanState = {
      ...state,
      groceries: newGroceries,
      wants: newWants,
      unplanned: newUnplanned,
    }

    await onImport(updatedState)
    setStep("input")
    setCsvText("")
    setParsedItems([])
    onOpenChange(false)
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-2xl max-h-[85vh] overflow-y-auto">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2 text-lg">
            <FileSpreadsheet className="size-5 text-primary" />
            Импорт выписки Т-Банка (CSV)
          </DialogTitle>
          <DialogDescription>
            Загрузите файл выписки или вставьте текст для автоматического распределения по категориям
          </DialogDescription>
        </DialogHeader>

        {notice&&<p className="text-xs text-muted-foreground" role="status">{notice}</p>}
        {step === "input" ? (
          <div className="space-y-4 py-2">
            <div className="flex flex-col items-center justify-center p-6 border-2 border-dashed rounded-xl bg-muted/20 hover:bg-muted/30 transition-colors cursor-pointer text-center relative">
              <input
                type="file"
                accept=".csv,.txt"
                onChange={handleFileUpload}
                className="absolute inset-0 opacity-0 cursor-pointer"
              />
              <UploadCloud className="size-8 text-muted-foreground mb-2" />
              <div className="font-semibold text-sm">Выберите файл выписки (.csv)</div>
              <div className="text-xs text-muted-foreground mt-1">
                или перетащите его сюда с компьютера
              </div>
            </div>

            <div className="space-y-2">
              <div className="text-xs font-semibold text-muted-foreground uppercase">
                Либо вставьте скопированный текст выписки:
              </div>
              <textarea
                rows={5}
                placeholder="17.08.2026; -3450; Супермаркеты; ВкусВилл&#10;16.08.2026; -1200; Транспорт; Яндекс Заправки"
                value={csvText}
                onChange={(e) => setCsvText(e.target.value)}
                className="w-full p-3 rounded-lg border bg-background font-mono text-xs focus:ring-1 focus:ring-primary outline-none"
              />
            </div>
          </div>
        ) : (
          <div className="space-y-4 py-2">
            <div className="flex items-center justify-between text-xs text-muted-foreground">
              <span>Найдено транзакций: {parsedItems.length}</span>
              <span>Выбрано к импорту: {parsedItems.filter((i) => i.selected).length}</span>
            </div>

            <div className="max-h-72 overflow-y-auto border rounded-lg divide-y">
              {parsedItems.map((item) => (
                <div
                  key={item.id}
                  className="flex items-center justify-between p-2.5 text-xs hover:bg-muted/30 gap-3"
                >
                  <div className="flex items-center gap-2 min-w-0">
                    <Checkbox
                      checked={item.selected}
                      onCheckedChange={(c) =>
                        setParsedItems((prev) =>
                          prev.map((i) => (i.id === item.id ? { ...i, selected: Boolean(c) } : i))
                        )
                      }
                    />
                    <div className="truncate font-medium">{item.name}</div>
                  </div>

                  <div className="flex items-center gap-3 shrink-0">
                    <Badge
                      variant={
                        item.category === "groceries"
                          ? "default"
                          : item.category === "wants"
                            ? "secondary"
                            : "outline"
                      }
                      className="text-[10px]"
                    >
                      {item.category === "groceries"
                        ? "Продукты"
                        : item.category === "wants"
                          ? "Хотелки"
                          : "Внеплановые"}
                    </Badge>
                    <span className="font-mono font-semibold">
                      {item.amount.toLocaleString("ru-RU")} ₽
                    </span>
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}

        <DialogFooter className="flex gap-2 sm:justify-end">
          {step === "preview" && (
            <Button variant="outline" onClick={() => setStep("input")}>
              Назад
            </Button>
          )}
          {step === "input" ? (
            <Button
              onClick={() => parseCSV(csvText)}
              disabled={!csvText.trim()}
            >
              Распознать
            </Button>
          ) : (
            <AnimatedButton
              label={`Импортировать (${parsedItems.filter((i) => i.selected).length})`}
              loadingLabel="Импорт..."
              successLabel="Импортировано!"
              onAction={handleConfirmImport}
            />
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

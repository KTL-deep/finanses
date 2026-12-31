import { strict as assert } from 'node:assert';
import { parseBank } from '../src/lib/bank-import.ts';
const header='Дата операции;Дата платежа;Статус;Сумма операции;Валюта операции;Сумма платежа;Валюта платежа;Категория;Описание';
const text=header+'\n31.12.2026 12:00:00;31.12.2026;OK;-12,34;USD;-1234,56;RUB;Продукты;"Магазин; тест"\n31.12.2026;31.12.2026;OK;100;RUB;100;RUB;Пополнение;Поступление\n31.12.2026;31.12.2026;DECLINED;-111;RUB;-111;RUB;Продукты;Неудача';
let r=await parseBank(text);assert.equal(r.items.length,1);assert.equal(r.items[0].amount,1234.56);assert.equal(r.items[0].name,'Магазин; тест');assert.equal(r.skipped,2);
assert.equal(r.items[0].id,(await parseBank(text)).items[0].id);
r=await parseBank('31.12.2026;123,45;Продукты\n31.12.2026;123,45;Продукты');assert.equal(r.items.length,2);assert.notEqual(r.items[0].id,r.items[1].id);assert.equal(r.items[0].amount,123.45);
r=await parseBank('31.12.2026;Магазин;не число');assert.equal(r.items.length,0);assert.equal(r.skipped,1);
console.log('PASS bank parser: date not amount, decimal/comma, quoted delimiter, RUB settlement, credits/declines skipped, stable duplicate IDs, ambiguous row skipped');

import { createRequire } from 'node:module'
const {chromium}=createRequire(import.meta.url)(process.env.PLAYWRIGHT_MODULE || 'playwright-core')
import fs from 'node:fs'
const env=JSON.parse(fs.readFileSync('/tmp/backups-e2e/env.json','utf8'))
const state=JSON.parse(fs.readFileSync('/tmp/backups-e2e/state.json','utf8'))
const base='http://'+env.METRIAL_BIND
const browser=await chromium.launch({executablePath:process.env.HOME+'/.cache/ms-playwright/chromium_headless_shell-1208/chrome-headless-shell-linux64/chrome-headless-shell'})
const context=await browser.newContext({viewport:{width:1440,height:1050}})
const response=await context.request.post(base+'/api/auth/login',{data:{email:'backups@example.test',password:'Backups-Test-2026!'}})
if(!response.ok())throw new Error('login '+response.status())
const page=await context.newPage();const errors=[]
page.on('pageerror',e=>errors.push(e.message));page.on('console',m=>{if(m.type()==='error')errors.push(m.text())})
for(const locale of ['', '/tr'])for(const theme of ['light','dark']){
 await page.goto(base+locale+'/backups')
 await page.evaluate(theme=>{localStorage.setItem('metrial-theme',theme);document.documentElement.classList.toggle('dark',theme==='dark')},theme)
 const title=locale?'Yedekler':'Backups'
 await page.getByRole('heading',{name:title,exact:true}).first().waitFor()
 await page.getByRole('cell',{name:'backup-source.test',exact:true}).first().waitFor()
 await page.screenshot({path:`/tmp/backups-e2e/admin-${locale?'tr':'en'}-${theme}.png`,fullPage:true})
 await page.goto(base+locale+`/subscriptions/${state.sub.id}?tab=backups`)
 await page.getByRole('tab',{name:title,exact:true}).waitFor()
 await page.getByRole('button',{name:locale?'Geri yükle':'Restore',exact:true}).and(page.locator('button:enabled')).first().click()
 await page.getByRole('dialog').waitFor()
 await page.screenshot({path:`/tmp/backups-e2e/restore-${locale?'tr':'en'}-${theme}.png`,fullPage:true})
 await page.keyboard.press('Escape')
}
if(errors.length)throw new Error(JSON.stringify(errors))
console.log('PASS admin and subscription backups, restore side peek, en/tr, light/dark, zero console/page errors')
await browser.close()

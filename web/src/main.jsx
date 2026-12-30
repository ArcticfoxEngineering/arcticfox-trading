import { Fragment, useDeferredValue, useEffect, useMemo, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { GlassTabs } from '@/components/liquid-glass'
import { GlassInput } from '@/components/liquid-glass/glass-input'
import changes from '../../CHANGELOG.md?raw'
import { sky } from './sky'
import './styles.css'

const APP = window.ARCTICFOX ?? { version: '', page: 'book', menu: [] }
const ORDER = ['en', 'id', 'ja', 'zh', 'ko', 'es', 'pt', 'de', 'fr', 'vi']

function read(text) {
  const words = {}, chapters = []
  for (const line of text.split(/\r?\n/)) {
    const here = chapters.at(-1)
    if (!line) continue
    if (line.startsWith('# ')) chapters.push({ title: line.slice(2), text: line, parts: [] })
    else if (!here) words[line.slice(0, line.indexOf('='))] = line.slice(line.indexOf('=') + 1)
    else {
      here.text += '\n' + line
      const kind = line.startsWith('1. ') ? 'step' : line.startsWith('! ') ? 'note' : 'text'
      here.parts.push({ kind, text: kind === 'step' ? line.slice(3) : kind === 'note' ? line.slice(2) : line })
    }
  }
  return { words, chapters }
}
const files = import.meta.glob('./text/*.txt', { query: '?raw', import: 'default', eager: true })
const BOOKS = Object.fromEntries(ORDER.map((l) => [l, read(files[`./text/${l}.txt`])]))

const NEWS = changes.split(/\r?\n/).reduce((v, line) => {
  if (line.startsWith('## ')) v.push({ title: line.slice(3), rows: [] })
  else if (v.length && line.trim()) {
    if (line.startsWith('- ')) v.at(-1).rows.push({ item: true, text: line.slice(2) })
    else if (/^\s/.test(line) && v.at(-1).rows.length) v.at(-1).rows.at(-1).text += ' ' + line.trim()
    else v.at(-1).rows.push({ text: line.replace(/^#+ /, '') })
  }
  return v
}, [])

const MENUS = APP.menu.reduce((v, [depth, label, key]) => {
  if (depth === 0) v.push({ title: label, path: [], rows: [] })
  else {
    const g = v.at(-1)
    g.path = [...g.path.slice(0, depth - 1), label]
    g.rows.push({ path: g.path, key })
  }
  return v
}, [])

function Rich({ text }) {
  return text.split('`').map((t, i) => (i % 2 ? <code key={i} className="rounded-md bg-[#16202f] px-1.5 py-0.5 font-mono text-[0.88em] break-words text-ice">{t.includes(' > ') ? t.replaceAll(' > ', ' › ') : t}</code> : <Fragment key={i}>{t}</Fragment>))
}

const has = (text, find) => text.toLowerCase().includes(find.trim().toLowerCase())
const store = { get: () => { try { return localStorage.getItem('lang') } catch { return null } }, set: (l) => { try { localStorage.setItem('lang', l) } catch {  } } }
const first = () => [store.get(), ...navigator.languages.map((l) => l.slice(0, 2))].find((l) => BOOKS[l]) ?? 'en'

function Book({ chapters, find }) {
  return chapters.filter((c) => has(c.text, find)).map((c) => (
    <section key={c.id} id={c.id} className="border-t border-line py-9 first:border-0 first:pt-0">
      <h2 className="mb-4 text-2xl font-semibold text-balance text-white">{c.title}</h2>
      {c.parts.map((p, i) => p.kind === 'step' ? (
        <div key={i} className="mb-2.5 flex gap-3">
          <span aria-hidden className="w-5 shrink-0 text-right font-mono text-dim tabular-nums">{c.parts.slice(0, i + 1).filter((q) => q.kind === 'step').length}</span>
          <p><Rich text={p.text} /></p>
        </div>
      ) : p.kind === 'note' ? <p key={i} className="mt-4 rounded-xl bg-[#101a28] px-4 py-3 text-[#b9cbdf]"><Rich text={p.text} /></p>
        : <p key={i} className="mb-4"><Rich text={p.text} /></p>)}
    </section>
  ))
}

function News({ find, only }) {
  const v = NEWS.map((n, i) => ({ ...n, id: `n${i}`, rows: find ? n.rows.filter((r) => r.item && has(r.text, find)) : n.rows })).filter((n) => n.rows.length)
  return <>{only && <p className="mb-8 text-dim">{only}</p>}{v.map((n) => (
    <section key={n.id} id={n.id} lang="en" className="border-t border-line py-9 first:border-0 first:pt-0">
      <h2 className="mb-5 text-2xl font-semibold text-white">{n.title}</h2>
      {n.rows.map((r, i) => r.item ? <p key={i} className="mb-2 border-l-2 border-line pl-4"><Rich text={r.text} /></p> : <h3 key={i} className="mt-6 mb-3 font-semibold text-ice"><Rich text={r.text} /></h3>)}
    </section>
  ))}</>
}

function Keys({ find, words }) {
  const v = MENUS.map((m, i) => ({ ...m, id: `m${i}`, rows: m.rows.filter((r) => has(`${m.title} ${r.path.join(' ')} ${r.key}`, find)) })).filter((m) => m.rows.length)
  return v.map((m) => (
    <section key={m.id} id={m.id} className="border-t border-line py-9 [content-visibility:auto] [contain-intrinsic-size:auto_900px] first:border-0 first:pt-0">
      <table className="w-full border-collapse text-left">
        <caption className="mb-4 text-left text-2xl font-semibold text-white">{m.title}</caption>
        <thead className="sr-only"><tr><th>{words.menu}</th><th>{words.key}</th></tr></thead>
        <tbody>{m.rows.map((r, i) => (
          <tr key={i} className="border-b border-line/60">
            <td className="py-1.5 pr-4">{r.path.length > 1 && <span className="text-dim">{r.path.slice(0, -1).join(' › ')} › </span>}{r.path.at(-1)}</td>
            <td className="py-1.5 text-right whitespace-nowrap">{r.key && <kbd className="rounded-md bg-[#16202f] px-2 py-0.5 font-mono text-sm text-ice">{r.key}</kbd>}</td>
          </tr>
        ))}</tbody>
      </table>
    </section>
  ))
}

function App() {
  const [page, setPage] = useState(APP.page), [lang, setLang] = useState(first), [typed, setTyped] = useState('')
  const find = useDeferredValue(typed)
  const canvas = useRef(null), slide = useRef(() => {})
  const { words, chapters: all } = BOOKS[lang]
  const chapters = useMemo(() => all.map((c, i) => ({ ...c, id: `c${i}` })), [all])
  useEffect(() => { slide.current = sky(canvas.current) }, [])
  useEffect(() => { slide.current(['book', 'news', 'keys'].indexOf(page)); scrollTo({ top: 0, behavior: 'instant' }) }, [page])
  useEffect(() => { document.documentElement.lang = lang; document.title = `${words[page]} · Arcticfox Trading`; store.set(lang) }, [lang, page, words])
  const list = page === 'book' ? chapters.filter((c) => has(c.text, find)) : page === 'news' ? NEWS.map((n, i) => ({ id: `n${i}`, title: n.title, text: n.rows.filter((r) => r.item).map((r) => r.text).join('\n') })).filter((n) => has(n.text, find))
    : MENUS.map((m, i) => ({ id: `m${i}`, title: m.title, text: m.rows.map((r) => `${m.title} ${r.path.join(' ')} ${r.key}`).join('\n') })).filter((m) => has(m.text, find))
  const pages = ['book', 'news', ...(MENUS.length ? ['keys'] : [])].map((p) => ({ value: p, label: words[p] }))
  return (
    <>
      <canvas ref={canvas} aria-hidden className="fixed inset-0 -z-10 h-full w-full" />
      <header className="sticky top-0 z-20 mx-auto flex max-w-6xl flex-wrap items-center gap-3 px-5 py-5">
        <GlassTabs size="lg" options={pages} value={page} onValueChange={(p) => { setTyped(''); setPage(p) }} aria-label="Arcticfox" />
        <span className="grow" />
        <GlassInput size="lg" type="search" value={typed} onChange={(e) => setTyped(e.target.value)} clearable={false} aria-label={words.find} placeholder={words.find} className="w-56" />
        
        <select value={lang} onChange={(e) => setLang(e.target.value)} aria-label={words.lang} className="h-12 rounded-full border border-white/15 bg-neutral-900/70 px-4 font-medium text-white backdrop-blur-md [&>option]:bg-night">
          {ORDER.map((l) => <option key={l} value={l}>{BOOKS[l].words.name}</option>)}
        </select>
      </header>
      <div className="mx-auto max-w-6xl px-5 pt-14 pb-24">
        <h1 className="text-5xl font-semibold tracking-tight text-balance text-white [text-shadow:0_2px_24px_#090d14]">{words[page]}</h1>
        <p className="mt-4 mb-12 max-w-2xl text-lg text-ink [text-shadow:0_1px_12px_#090d14]">{page === 'book' ? words.intro : `Arcticfox Trading ${APP.version}`}<br /><span className="text-dim">{words.hint}</span></p>
        <div className="grid items-start gap-6 lg:grid-cols-[16rem_minmax(0,1fr)]">
          <nav aria-label={words[page]} className="rounded-2xl bg-night p-3 [scrollbar-width:thin] [scrollbar-color:#223047_transparent] lg:sticky lg:top-24 lg:max-h-[calc(100vh-8rem)] lg:overflow-y-auto">
            {list.map((c) => <a key={c.id} href={`#${c.id}`} className="block rounded-lg px-3 py-1.5 text-[15px] text-dim transition-colors hover:bg-[#16202f] hover:text-white">{c.title}</a>)}
          </nav>
          <main className="min-w-0 rounded-2xl bg-night px-6 py-8 text-[17px] leading-relaxed sm:px-10">
            {!list.length && <p className="text-dim">{words.none}</p>}
            {page === 'book' ? <Book chapters={chapters} find={find} /> : page === 'news' ? <News find={find} only={lang !== 'en' && words.only} /> : <Keys find={find} words={words} />}
          </main>
        </div>
      </div>
    </>
  )
}

createRoot(document.getElementById('root')).render(<App />)

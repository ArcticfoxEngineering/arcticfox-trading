import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { defineConfig } from 'vite'
import { viteSingleFile } from 'vite-plugin-singlefile'

const LICENCES = { 'Liquid Glass UI': 'src/components/liquid-glass/LICENSE', React: 'node_modules/react/LICENSE', 'UI SDK': 'node_modules/@ui-sdk/react/LICENSE', 'Tailwind CSS': 'node_modules/tailwindcss/LICENSE' }
const licences = { name: 'licences', transformIndexHtml: () => Object.entries(LICENCES).map(([name, file]) => ({ tag: 'script', attrs: { type: 'text/plain', 'data-licence': name }, children: `${name}\n${readFileSync(new URL(file, import.meta.url), 'utf8')}`, injectTo: 'body' })) }

export default defineConfig({
  plugins: [react(), tailwindcss(), viteSingleFile(), licences],
  resolve: { alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) } },
  server: { fs: { allow: ['..'] } },
})

import { readFileSync } from 'node:fs'
import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { defineConfig, type Plugin } from 'vite'

// the name and the icon stand in the folder `brand`, once for the whole repository
const product = readFileSync(new URL('../brand/name.txt', import.meta.url), 'utf8').trim()

/** Puts the product's name into index.html. */
const nameInPage: Plugin = {
  name: 'name-in-page',
  transformIndexHtml: { order: 'pre', handler: (html) => html.replaceAll('%PRODUCT%', product) },
}

const packages = (...names: string[]) => new RegExp(`node_modules/(${names.join('|')})/`)

export default defineConfig({
  plugins: [react(), tailwindcss(), nameInPage],
  define: { __PRODUCT__: JSON.stringify(product) },
  resolve: { alias: { '@': '/src' } },
  // its files are served as they are: /icon.svg
  publicDir: '../brand',
  clearScreen: false,
  server: {
    port: 5174,
    strictPort: true,
    // the program in the role `web`, started without a certificate
    proxy: { '/api': { target: 'http://127.0.0.1:8080', ws: true } },
  },
  build: {
    target: 'es2022',
    sourcemap: true,
    rolldownOptions: {
      output: {
        // libraries stand apart, so a new version of the screens does not load them again
        codeSplitting: {
          groups: [
            { name: 'react', test: packages('react', 'react-dom', 'scheduler') },
            { name: 'tanstack', test: packages('@tanstack') },
            { name: 'base-ui', test: packages('@base-ui') },
            { name: 'charts', test: packages('echarts', 'zrender') },
            { name: 'vendor', test: /node_modules\// },
          ],
        },
      },
    },
  },
})

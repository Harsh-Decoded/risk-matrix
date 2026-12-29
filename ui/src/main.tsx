import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { RouterProvider } from '@tanstack/react-router'
import { clientWindow } from './lib/clientWindow'
import { ApiError, session } from './lib/server/api'
import { router } from './router'
import { theme } from './lib/theme'
import { appearance } from './lib/appearance'
// Fonts bundled with the UI (the server allows no fonts from elsewhere): Inter (the default) or Roboto for words, picked in
// Appearance (400 / 500 / 700), and a figure face for figures and ids (400): Roboto Mono (the default), JetBrains Mono,
// IBM Plex Mono, or the word faces. Latin + Latin Extended (₹ is in the Latin
// Extended subset); a file loads only when shown, so the face not picked costs nothing.
import '@fontsource/inter/latin-400.css'
import '@fontsource/inter/latin-ext-400.css'
import '@fontsource/inter/latin-500.css'
import '@fontsource/inter/latin-ext-500.css'
import '@fontsource/inter/latin-700.css'
import '@fontsource/inter/latin-ext-700.css'
import '@fontsource/roboto/latin-400.css'
import '@fontsource/roboto/latin-ext-400.css'
import '@fontsource/roboto/latin-500.css'
import '@fontsource/roboto/latin-ext-500.css'
import '@fontsource/roboto/latin-700.css'
import '@fontsource/roboto/latin-ext-700.css'
import '@fontsource/roboto-mono/latin-400.css'
import '@fontsource/roboto-mono/latin-ext-400.css'
import '@fontsource/jetbrains-mono/latin-400.css'
import '@fontsource/jetbrains-mono/latin-ext-400.css'
import '@fontsource/ibm-plex-mono/latin-400.css'
import '@fontsource/ibm-plex-mono/latin-ext-400.css'
import './globals.css'

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      staleTime: 5_000,
      // retry transient failures only; auth / permission errors are final
      retry: (n, err) => !(err instanceof ApiError && err.status < 500) && n < 2,
    },
  },
})

// the next user of this tab must not find what this one has read
session.subscribe(() => {
  if (session.get()) return
  queryClient.clear()
  clientWindow.close()
})

theme.init()
appearance.init()

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <QueryClientProvider client={queryClient}>
      <RouterProvider router={router} />
    </QueryClientProvider>
  </StrictMode>,
)

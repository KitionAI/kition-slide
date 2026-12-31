import { createRoot } from 'react-dom/client'
import { connectHost, createKitStrings } from '@kition/base/editor'
import '@kition/base/editor/styles.css'
import './app.css'
import { App } from './App'
import { CATALOGS } from './strings'
import manifest from '../../kit.json'
import './commandIcons'

const root = createRoot(document.getElementById('root')!)

// Opened outside a host, the page says where it belongs instead of waiting forever.
const alone = window.setTimeout(() => {
  const t = createKitStrings(CATALOGS, navigator.language)
  root.render(<div className="kui-alone">{t('noHost')}</div>)
}, 3000)

// `lease` and `history-authors` for live editing; the editor announces `live-editing` itself once
// the engine is open against a host that offers it.
void connectHost({ id: 'kit.slide', version: '0.2.2026123007', capabilities: ['ai', 'kdm-state', 'presence', 'lease', 'history-authors'], brand: manifest.ui.brand, display: manifest.ui.display, exports: manifest.exports, exportData: manifest.agent.export.data, agent: manifest.agent }).then((host) => {
  window.clearTimeout(alone)
  // No StrictMode: its doubled effects would open the document twice, in two engine workers.
  root.render(<App host={host} />)
})

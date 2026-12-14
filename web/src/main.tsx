import { createRoot } from 'react-dom/client'
import { connectHost, createKitStrings } from '@kition/sdk/editor'
import '@kition/sdk/editor/styles.css'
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
const kit = {
  id: 'kit.slide', version: '0.2.2',
  capabilities: ['ai', 'replica', 'presence', 'lease', 'history-authors'],
  hostComments: { reveal: true, pick: true },
  brand: manifest.ui.brand, display: manifest.ui.display, exports: manifest.exports, exportData: manifest.agent.export.data, agent: manifest.agent,
}
void connectHost(kit).then((host) => {
  window.clearTimeout(alone)
  // No StrictMode: its doubled effects would open the document twice, in two engine workers.
  root.render(<App host={host} />)
})

import './usb-rear-map.css'
import { invoke } from '@tauri-apps/api/core'
import { open, save } from '@tauri-apps/plugin-dialog'

// Coordinates follow the rear-panel photograph, viewed from outside the PC.
const defaultPorts = [
  ['a1', 'A', 11, 23], ['a2', 'A', 11, 49],
  ['a3', 'A', 23, 23], ['a4', 'A', 23, 49],
  ['a5', 'A', 35, 23], ['a6', 'A', 35, 49],
  ['a7', 'A', 66, 56], ['a8', 'A', 81, 56],
  ['c1', 'C', 10, 82], ['c2', 'C', 19, 82],
  ['c3', 'C', 28, 82], ['c4', 'C', 37, 82],
  ['c5', 'C', 46, 82], ['c6', 'C', 66, 82],
  ['c7', 'C', 81, 82],
]

const connector = type => type === 'A'
  ? '<svg viewBox="0 0 100 44" aria-hidden="true"><rect x="2" y="2" width="96" height="40" rx="3" fill="#aeb7c5"/><rect x="7" y="7" width="86" height="30" rx="1" fill="#080b12"/><path d="M13 12h74v11H13z" fill="#be3455"/><path d="M22 13v7m11-7v7m11-7v7m11-7v7m11-7v7m11-7v7" stroke="#e88c9d" stroke-width="3"/><path d="M15 36v-6m70 6v-6" stroke="#d7dce4" stroke-width="4"/></svg>'
  : '<svg viewBox="0 0 100 44" aria-hidden="true"><rect x="2" y="4" width="96" height="36" rx="18" fill="#b4bfcb"/><rect x="7" y="9" width="86" height="26" rx="13" fill="#080b12"/><rect x="18" y="18" width="64" height="8" rx="4" fill="#8593a6"/><path d="M24 20h52" stroke="#d2b77c" stroke-width="2"/></svg>'
const escapeHtml = value => String(value ?? '').replace(/[&<>"']/g, character => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[character])

export function mountUsbRearMap(root, { controllers, host, selectController, controllerOwner = () => '', detectedController = () => null, autoAssignDetected = false, showTransferActions = true, onAutoAssigned = () => {}, onAutoAssignUnavailable = () => {} }) {
  let selected = null
  let mapping = {}
  let ports = defaultPorts.map(port => [...port])
  let mapMessage = ''
  const storageKey = () => `hyperbridgeRearUsbMap:${host()}`
  const layoutKey = () => `hyperbridgeRearUsbLayout:${host()}`
  function normalizeLayout(value) {
    const source = Array.isArray(value) ? value : value?.ports
    if (!Array.isArray(source)) throw new Error('The imported file does not contain a vector port layout.')
    const normalized = source.map(port => {
      const entry = Array.isArray(port)
        ? { id: port[0], type: port[1], x: port[2], y: port[3] }
        : port
      const id = String(entry.id || '').toLowerCase()
      const type = String(entry.type || '').toUpperCase()
      const x = Number(entry.x), y = Number(entry.y)
      if (!/^[ac]\d+$/.test(id) || !['A', 'C'].includes(type) || !Number.isFinite(x) || !Number.isFinite(y) || x < 0 || x > 100 || y < 0 || y > 100) {
        throw new Error('The imported vector layout contains an invalid USB port.')
      }
      return [id, type, x, y]
    })
    const expected = defaultPorts.map(([id]) => id).sort().join(',')
    const received = [...new Set(normalized.map(([id]) => id))].sort().join(',')
    if (received !== expected || normalized.length !== defaultPorts.length) throw new Error('The imported vector layout is incomplete or contains duplicate ports.')
    return normalized
  }
  function read() {
    try { mapping = JSON.parse(localStorage.getItem(storageKey()) || '{}') } catch { mapping = {} }
    try {
      const savedLayout = localStorage.getItem(layoutKey())
      ports = savedLayout ? normalizeLayout(JSON.parse(savedLayout)) : defaultPorts.map(port => [...port])
    } catch { ports = defaultPorts.map(port => [...port]) }
  }
  async function exportMap() {
    read()
    const payload = {
      format: 'hyperbridge-usb-rear-map',
      version: 1,
      server: host(),
      exportedAt: new Date().toISOString(),
      controllerMappings: mapping,
      vectorLayout: {
        coordinateSystem: 'percent-from-top-left',
        view: 'rear-of-pc',
        ports: ports.map(([id, type, x, y]) => ({ id, type, x, y }))
      }
    }
    const contents = JSON.stringify(payload, null, 2)
    const suggestedName = `hyperbridge-usb-map-${host().replace(/[^a-z0-9.-]+/gi, '-')}.json`
    try {
      const directory = await invoke('usb_map_directory')
      const path = await save({
        defaultPath: `${directory}\\${suggestedName}`,
        filters: [{ name: 'HyperBridge USB map', extensions: ['json'] }]
      })
      if (!path) return
      await invoke('save_usb_map_file', { path, contents })
      mapMessage = `Map saved in ${directory}.`
      render()
    } catch (error) {
      mapMessage = `Save As failed: ${error?.message || error}`
      render()
    }
  }
  async function importMap(contents) {
    const payload = JSON.parse(contents)
    if (payload?.format !== 'hyperbridge-usb-rear-map') throw new Error('This is not a HyperBridge rear USB map file.')
    const importedPorts = normalizeLayout(payload.vectorLayout)
    const importedMapping = payload.controllerMappings
    if (!importedMapping || typeof importedMapping !== 'object' || Array.isArray(importedMapping)) throw new Error('The imported file does not contain controller mappings.')
    const validIds = new Set(importedPorts.map(([id]) => id))
    mapping = Object.fromEntries(Object.entries(importedMapping).filter(([id, pci]) => validIds.has(id) && controllers.includes(pci)))
    ports = importedPorts
    localStorage.setItem(storageKey(), JSON.stringify(mapping))
    localStorage.setItem(layoutKey(), JSON.stringify(ports))
    selected = null
    mapMessage = 'Mappings and vector layout imported.'
    render()
  }
  function render() {
    read()
    const instruction = mapMessage || (autoAssignDetected ? 'Click the physical receptacle where the listened USB is connected.' : 'Left-click a receptacle to assign its controller number.')
    root.innerHTML = `<div class="rear-usb-heading"><div><b>Rear USB ports</b><span>${instruction}</span></div>${showTransferActions ? '<div class="rear-usb-map-actions"><button type="button" data-export-map>Export</button><button type="button" data-import-map>Import</button></div>' : ''}</div>
      <div class="rear-usb-panel">${ports.map(([id, type, x, y]) => {
        const pci = mapping[id]
        const number = controllers.indexOf(pci) + 1
        const isLiveController = pci && pci === detectedController()
        const controllerLabel = number ? `Controller ${number}` : 'Not mapped'
        const pciLabel = number ? pci.replace(/^0000:/, '') : 'Select port'
        const owner = number ? (controllerOwner(pci) || 'Not assigned') : ''
        const ownerCopy = escapeHtml(owner)
        return `<button type="button" class="rear-usb-port type-${type.toLowerCase()} ${selected === id ? 'selected' : ''} ${number ? 'mapped' : ''} ${isLiveController ? 'live-controller' : ''}" data-port="${id}" style="--x:${x}%;--y:${y}%;--controller-color:hsl(${number ? 178 + ((number - 1) * 31) : 210} 72% 65%)" title="USB-${type} ${id.slice(1)} · ${controllerLabel}${number ? ` · PCI ${pci} · ${ownerCopy}` : ''}" aria-label="USB-${type} ${id.slice(1)}, ${controllerLabel}${number ? `, PCI ${pci}, attached to ${ownerCopy}` : ''}" aria-pressed="${selected === id}">${connector(type)}<span class="rear-usb-port-label"><b>${controllerLabel}</b><small>${pciLabel}</small>${number ? `<em>${ownerCopy}</em>` : ''}</span></button>`
      }).join('')}</div>`
    if (showTransferActions) {
      root.querySelector('[data-export-map]').addEventListener('click', () => { exportMap() })
      root.querySelector('[data-import-map]').addEventListener('click', async () => {
        try {
          const directory = await invoke('usb_map_directory')
          const path = await open({
            defaultPath: directory,
            multiple: false,
            directory: false,
            filters: [{ name: 'HyperBridge USB map', extensions: ['json'] }]
          })
          if (!path) return
          await importMap(await invoke('read_usb_map_file', { path }))
        }
        catch (error) { mapMessage = String(error?.message || error); render() }
      })
    }
    root.querySelectorAll('[data-port]').forEach(button => button.addEventListener('click', () => {
      selected = button.dataset.port
      if (autoAssignDetected) {
        const controller = detectedController()
        if (!controller || !controllers.includes(controller)) {
          onAutoAssignUnavailable(selected)
          render()
          return
        }
        mapping[selected] = controller
        localStorage.setItem(storageKey(), JSON.stringify(mapping))
        selectController(controller, selected)
        onAutoAssigned(selected, controller, controllers.indexOf(controller) + 1)
      } else {
        selectController(mapping[selected] || null, selected)
      }
      render()
    }))
  }
  render()
  return render
}

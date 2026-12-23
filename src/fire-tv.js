import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { open } from '@tauri-apps/plugin-dialog'
import preset from './erics-tv-preset.json'
import './fire-tv.css'

export const fireTvRigName = preset.title
export const fireTvLayouts = [{ id: preset.id, title: preset.title }]
export const fireTvMarkup = `
  <section id="fireTvView" class="panel tool-view hidden">
    <form id="fireTvEditor">
      <label class="fire-tv-target"><span>Fire TV IPv4</span><input name="target" placeholder="192.168.1.40" required></label>
      <section class="projectivy-controls" aria-label="Projectivy settings controls">
        <div class="projectivy-toolbar">
          <button type="button" class="btn primary" data-tv-action="settings">Open Projectivy Settings</button>
          <button type="button" class="btn secondary" data-tv-action="refresh">Refresh Screen</button>
        </div>
        <div class="projectivy-remote-view">
          <div class="projectivy-screen"><img id="projectivyScreen" alt="Current Firestick screen" hidden><p id="projectivyScreenHint">Open Settings to adjust Projectivy on your Firestick.</p></div>
          <div class="projectivy-remote" aria-label="Fire TV remote">
            <button type="button" class="btn secondary remote-up" data-tv-action="up" aria-label="Up">Up</button>
            <button type="button" class="btn secondary remote-left" data-tv-action="left" aria-label="Left">Left</button>
            <button type="button" class="btn primary remote-select" data-tv-action="select">OK</button>
            <button type="button" class="btn secondary remote-right" data-tv-action="right" aria-label="Right">Right</button>
            <button type="button" class="btn secondary remote-down" data-tv-action="down" aria-label="Down">Down</button>
            <button type="button" class="btn secondary remote-back" data-tv-action="back">Back</button>
          </div>
        </div>
        <p class="muted">Use the arrows and OK to change settings. Changes save directly on the Firestick. The screen refreshes after each control.</p>
      </section>
      <details><summary>Eric's TV preset from OmniRig</summary>
      <div class="erics-tv-preview" aria-label="Eric's TV preset">
        <header><h2>Eric's TV</h2><span class="erics-tv-native-settings">Settings</span></header>
        <div class="erics-tv-apps">${preset.tiles.map((tile, index) => `<div class="erics-tv-app erics-tv-app-${index}"><span>${tile.name}</span></div>`).join('')}</div>
      </div>
      <p class="muted">Applies the fixed app order and minimum tile zoom through Projectivy's controls. Missing apps are reported; your apps are not uninstalled.</p>
      <button type="submit" class="btn primary">Apply Eric's TV to Firestick</button>
      <p class="muted">Applying this preset replaces your app order and tile zoom with the preset values.</p>
      </details>
      <p id="fireTvStatus" role="status">Ready to apply the built-in Projectivy preset.</p>
    </form>
  </section>`

export function mountFireTvEditor() {
  const form = document.querySelector('#fireTvEditor')
  const status = document.querySelector('#fireTvStatus')
  const submit = form.querySelector('[type=submit]')
  const { target } = form.elements
  const storageKey = 'hyperbridgeFireTvLayout'
  let saved
  try { saved = JSON.parse(localStorage.getItem(storageKey)) } catch {}
  target.value = saved?.target || ''
  const update = () => localStorage.setItem(storageKey, JSON.stringify({ target: target.value.trim(), preset: preset.id, revision: preset.revision }))
  form.addEventListener('input', update)
  const discover = document.querySelector('#discoverFireTv')
  const connect = document.querySelector('#fireTvConnect')
  const connectAddress = document.querySelector('#fireTvConnectAddress')
  const connectionStatus = document.querySelector('#fireTvConnectionStatus')
  const install = document.querySelector('#installFireTvProjectivy')
  const discoveryStatus = document.querySelector('#fireTvDiscoveryStatus')
  const results = document.querySelector('#fireTvDiscoveryResults')
  let connectedAddress = ''
  let busy = false
  const sync = () => {
    install.disabled = busy || !connectedAddress || connectAddress.value.trim() !== connectedAddress
    discover.disabled = busy
    connect.querySelector('[type=submit]').disabled = busy
    submit.disabled = busy
    target.disabled = busy
    connectAddress.disabled = busy
    form.querySelectorAll('[data-tv-action]').forEach(button => { button.disabled = busy })
  }
  connectAddress.value = target.value
  target.addEventListener('input', () => { connectAddress.value = target.value; sync() })
  connectAddress.addEventListener('input', sync)
  form.querySelectorAll('[data-tv-action]').forEach(button => button.addEventListener('click', async () => {
    if (busy || !target.reportValidity()) return
    const address = target.value.trim()
    busy = true; sync()
    status.textContent = 'Waiting for Firestick...'
    try {
      if (connectedAddress !== address) {
        await invoke('connect_fire_tv', { target: address })
        connectedAddress = address; connectAddress.value = address; update()
      }
      const screen = await invoke('control_fire_tv', { target: address, action: button.dataset.tvAction })
      const img = document.querySelector('#projectivyScreen')
      img.src = screen; img.hidden = false
      document.querySelector('#projectivyScreenHint').hidden = true
      status.textContent = 'Screen updated. Your changes are saved by Projectivy on the Firestick.'
    } catch (error) { status.textContent = String(error) }
    finally { busy = false; sync() }
  }))
  install.addEventListener('click', async () => {
    if (busy) return
    busy = true; sync()
    try {
      const apk = await open({ title: 'Select the official Projectivy Launcher APK', filters: [{ name: 'Android APK', extensions: ['apk'] }] })
      if (!apk) return
      connectionStatus.textContent = 'Installing Projectivy over ADB...'
      connectionStatus.textContent = await invoke('install_fire_tv_projectivy', { target: connectedAddress, apk })
    } catch (error) { connectionStatus.textContent = String(error) }
    finally { busy = false; sync() }
  })
  connect.addEventListener('submit', async event => {
    event.preventDefault()
    if (busy) return
    busy = true; connectedAddress = ''; sync()
    const address = connectAddress.value.trim()
    connectionStatus.textContent = 'Connecting over ADB. Check the TV for an approval prompt.'
    try {
      connectionStatus.textContent = await invoke('connect_fire_tv', { target: address })
      connectedAddress = address; target.value = address; update()
    } catch (error) { connectionStatus.textContent = String(error) }
    finally { busy = false; sync() }
  })
  discover.addEventListener('click', async () => {
    if (busy) return
    busy = true; sync(); results.replaceChildren()
    discoveryStatus.textContent = 'Looking for Fire TV devices on your network...'
    try {
      const devices = await invoke('discover_fire_tv')
      const select = address => {
        target.value = address; connectAddress.value = address; update(); sync()
        discoveryStatus.textContent = `Found Fire TV at ${address}. Click Connect to Fire TV.`
      }
      if (devices.length === 1) select(devices[0])
      else {
        discoveryStatus.textContent = devices.length ? 'Select your Fire TV.' : 'No Fire TV replied. Wake it and check the network.'
        for (const address of devices) {
          const button = document.createElement('button')
          button.type = 'button'; button.className = 'btn secondary'; button.textContent = address
          button.addEventListener('click', () => select(address)); results.append(button)
        }
      }
    } catch (error) { discoveryStatus.textContent = String(error) }
    finally { busy = false; sync() }
  })
  form.addEventListener('submit', async event => {
    event.preventDefault()
    if (busy) return
    const address = target.value.trim()
    busy = true; sync()
    let unlisten
    status.textContent = 'Connecting to Fire TV...'
    try {
      await invoke('connect_fire_tv', { target: address })
      unlisten = await listen('erics-tv-progress', event => {
        if (event.payload.target === address) status.textContent = event.payload.message
      })
      const result = await invoke('apply_erics_tv', { target: address })
      const missing = result.missing || []
      status.textContent = missing.length
        ? `Applied and verified: ${result.installed.join(', ')}. Not installed: ${missing.join(', ')}. Install those apps from the Fire TV Appstore, then apply again to add them automatically in the preset order.`
        : "Eric's TV applied and verified on your Firestick. All five apps are in the preset order."
      localStorage.setItem('hyperbridgeEricsTvLastApply', JSON.stringify({ address, ...result, time: new Date().toISOString() }))
    } catch (error) { status.textContent = `Eric's TV update stopped: ${String(error)}` }
    finally { unlisten?.(); busy = false; sync() }
  })
  sync()
}

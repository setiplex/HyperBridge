// Charts contain only samples received from the host. No synthetic history.
const escape = value => String(value).replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]))
const valid = n => typeof n === 'number' && Number.isFinite(n)
const ratio = (used, total) => valid(used) && total > 0 ? Math.min(100, Math.max(0, used / total * 100)) : null
const bytes = n => {
  if (!valid(n)) return '—'
  const unit = Math.min(4, Math.max(0, Math.floor(Math.log(Math.max(1, n)) / Math.log(1024))))
  return `${(n / 1024 ** unit).toLocaleString(undefined, { maximumFractionDigits: 1 })} ${['B','KB','MB','GB','TB'][unit]}`
}
const pct = n => valid(n) ? `${n.toFixed(1)}%` : '—'
export function sampleStats(stats, time = Date.now()) {
  return { time, pools: stats.pools, hosts: stats.hosts, vms: stats.vms,
    ram: ratio(stats.ram_used, stats.ram_total), cpu: stats.cpu_percent,
    storage: ratio(stats.storage_used, stats.storage_total), disk_io: stats.storage_activity,
    alarms: stats.alarms, tasks: stats.tasks }
}
export function sparkline(history, key, id) {
  const samples = history.filter(p => valid(p[key]))
  const grid = [16, 42, 68].map(y => `<path d="M0 ${y}H300" class="chart-grid"/>`).join('')
  if (!samples.length) return `<svg viewBox="0 0 300 80" preserveAspectRatio="none" aria-hidden="true">${grid}</svg>`
  const ceiling = ['ram','cpu','storage'].includes(key) ? 100 : Math.max(1, ...samples.map(p => p[key])) * 1.2
  const end = samples.at(-1).time, start = Math.min(end - 300000, samples[0].time)
  const points = samples.map(p => [4 + (p.time - start) / (end - start) * 292, 74 - Math.min(1, Math.max(0,p[key]) / ceiling) * 66])
  const path = points.map(([x,y], i) => `${i ? 'L' : 'M'}${x.toFixed(2)},${y.toFixed(2)}`).join(' ')
  const last = points.at(-1), first = points[0]
  return `<svg viewBox="0 0 300 80" preserveAspectRatio="none" role="img" aria-label="${escape(key)}: ${samples.length} measured samples"><defs><linearGradient id="${id}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="currentColor" stop-opacity=".3"/><stop offset="1" stop-color="currentColor" stop-opacity="0"/></linearGradient></defs>${grid}${points.length > 1 ? `<path d="${path} L${last[0]},80 L${first[0]},80 Z" fill="url(#${id})"/><path d="${path}" class="chart-line"/>` : ''}<circle cx="${last[0]}" cy="${last[1]}" r="3" fill="currentColor"/></svg>`
}
function ring(percent, label) {
  return `<svg class="telemetry-ring" viewBox="0 0 100 100" role="img" aria-label="${escape(label)}"><circle class="ring-track" cx="50" cy="50" r="39"/><circle class="ring-value" cx="50" cy="50" r="39" pathLength="100" stroke-dasharray="${percent ?? 0} 100" transform="rotate(-90 50 50)"/><text x="50" y="49" class="ring-label">${valid(percent) ? Math.round(percent) + '%' : '—'}</text><text x="50" y="63" class="ring-caption">CAPACITY</text></svg>`
}
function topology(count, icon) {
  return `<div class="telemetry-nodes">${Array.from({length: Math.min(8, Math.max(1, count || 0))}, (_,i) => `<span class="telemetry-node ${count ? 'online' : ''}"><i data-lucide="${icon}"></i><small>${count ? String(i+1).padStart(2,'0') : '—'}</small></span>`).join('')}${count > 8 ? `<span class="node-more">+${count-8}</span>` : ''}</div>`
}
export function dashboardMarkup(all, stats, history, error = '') {
  const s = stats || {}, sample = stats ? sampleStats(stats) : {}
  const count = n => valid(n) ? n.toLocaleString() : '—'
  const definitions = [
    ['pools','Pools','cloud',count(s.pools),'Resource pools','cyan'],
    ['hosts','Hosts','server',count(s.hosts),'Registered compute hosts','blue'],
    ['vms','Virtual machines','monitor',count(s.vms),'Machines in this pool','violet'],
    ['ram',all ? 'Memory' : 'Guest memory use','memory-stick',bytes(s.ram_used),all ? 'Host memory in use' : s.guest_telemetry ? 'Used inside the guest OS' : 'Guest connection unavailable','cyan'],
    ['cpu','CPU utilization','cpu',pct(s.cpu_percent),`${count(s.cpu_count)} ${all ? 'logical processors' : 'virtual processors'}`,'violet'],
    ['storage','Storage','hard-drive',bytes(s.storage_used),all ? 'Storage repository usage' : s.guest_telemetry ? 'Used on the guest system disk · graph shows I/O' : 'Physical backing · guest connection unavailable','blue'],
    ['alarms','Alarms','triangle-alert',count(s.alarms),'Retained XCP alerts · priority 1–3','amber'],
    ['tasks','Pending tasks','list-todo',count(s.tasks),all ? 'Pending XCP operations' : 'Current VM operations','cyan'],
    ['users','Users','users','—',all ? 'Guest accounts across VMs' : 'Accounts inside this guest','violet']
  ]
  return definitions.slice(all ? 0 : 3).map(([key,title,icon,value,detail,color]) => {
    const unavailable = key === 'users' || !stats || !valid(sample[key])
    let graphic = ''
    if (key === 'pools' || key === 'hosts') graphic = topology(s[key],icon)
    else if (key === 'vms') {
      const running = s.running_vms, off = valid(running) ? Math.max(0,s.vms-running) : null
      graphic = `<div class="fleet-status"><div class="fleet-track"><i style="width:${s.vms && valid(running) ? running/s.vms*100 : 0}%"></i></div><div class="chart-legend"><span><i></i>${count(running)} running</span><span><i class="muted-dot"></i>${count(off)} other states</span></div></div>`
    } else if (key === 'ram') graphic = `<div class="capacity-layout">${ring(sample.ram,'Memory utilization')}<div><small>CONFIGURED CAPACITY</small><b>${bytes(s.ram_total)}</b><span>${valid(s.ram_used) ? `${bytes(Math.max(0,s.ram_total-s.ram_used))} remaining` : 'Guest use unavailable'}</span></div></div>`
    else if (key === 'storage') graphic = `<div class="storage-capacity"><div class="storage-segments">${Array.from({length:24},(_,i)=>`<i class="${valid(sample.storage) && i < sample.storage / 100 * 24 ? 'filled' : ''}"></i>`).join('')}</div><div class="chart-legend"><span>${pct(sample.storage)} allocated</span><span>${bytes(s.storage_total)} capacity</span></div></div>`
    else if (key === 'alarms' || key === 'tasks') graphic = `<div class="telemetry-condition"><i data-lucide="${unavailable ? 'circle-alert' : s[key] ? icon : 'check-circle-2'}"></i><div><b>${unavailable ? 'Waiting for telemetry' : s[key] ? (key === 'alarms' ? 'Review host alerts' : 'Operations in progress') : (key === 'alarms' ? 'No retained alerts' : 'Queue is clear')}</b><span>${unavailable ? 'No measurement available' : key === 'alarms' ? 'Reported by XCP-ng' : 'Refreshes with the host'}</span></div></div>`
    else if (key === 'users') graphic = `<div class="telemetry-condition users-unavailable"><i data-lucide="users"></i><div><b>Guest connection required</b><span>XCP-ng does not report guest account counts.</span></div></div>`
    const latest = history.at(-1)
    const trendKey = key === 'storage' && !all ? 'disk_io' : key
    const status = error ? 'STALE' : unavailable ? 'NO DATA' : 'LIVE'
    return `<article class="metric-card telemetry-card tone-${color} ${error ? 'telemetry-stale' : ''}" data-metric="${key}"><header><i data-lucide="${icon}"></i><h3>${title}</h3><span class="telemetry-badge ${status === 'LIVE' ? 'is-live' : ''}" title="${escape(error || detail)}"><i></i>${status}</span></header><div class="telemetry-content"><div class="telemetry-reading"><strong>${value}</strong><span>${escape(detail)}</span></div>${graphic}<div class="telemetry-trend ${key === 'cpu' ? 'primary-trend' : ''}">${key === 'users' ? '<div class="guest-data-placeholder">Connect a guest to see account activity</div>' : sparkline(history,trendKey,`gradient-${key}`)}</div><footer><span>${key === 'users' ? 'Guest telemetry unavailable' : key === 'storage' && !all ? '5 MIN DISK I/O' : history.length > 1 ? '5 MIN HISTORY' : 'COLLECTING HISTORY'}</span><span>${error ? 'Connection interrupted' : latest && !unavailable ? new Date(latest.time).toLocaleTimeString() : 'Awaiting data'}</span></footer></div></article>`
  }).join('')
}

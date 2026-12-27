// Live editing's lease dispatch against a fake coordinating host (owner 2026-12-03, L2 and L4).
// L2: a drag takes its leases at the press and writes at the release; before the release writes,
// every lease the press took is reconfirmed, and one lost meanwhile (expired while the connection
// was down, held by someone else now, or the host unreachable) drops the drag and tells the person.
// L4: an edit whose leases the engine cannot plan is refused with a notice, never run unleased.
import test from 'node:test'
import assert from 'node:assert/strict'
import { agentScopeFor, gestureState, installLeases, leaseDispatch } from './leaseDispatch.ts'

const ME = { principalId: 'me', name: 'Me', self: true }
const ANN = { principalId: 'ann', name: 'Ann', color: '#bd4776', self: false }
const SHAPE = JSON.stringify({ type: 'object', page: 'slide-1', id: 'shape-1' })

const t = (key, values = {}) => `${key}${values.name ? ` ${values.name}` : ''}`

/** A coordinating host and the SDK's lease calls over it, as `kitLeases` and `withObjectLease` behave. */
function fakeHost() {
  const notices = []
  const state = { leases: [], reachable: true, asked: [] }
  const host = { init: { capabilities: ['lease'] }, readOnly: false, notify: (notice) => notices.push(notice) }
  const heldByOther = (scope) => state.leases.find((l) => !l.holder.self && l.scope === scope) ?? null
  const store = {
    available: true,
    list: () => state.leases,
    heldByOther,
    acquire: async (scope) => {
      state.asked.push(scope)
      if (!state.reachable) return { granted: false, reason: 'unavailable', holder: null }
      const other = heldByOther(scope)
      if (other) return { granted: false, reason: 'held', holder: other.holder }
      const lease = { scope, holder: ME }
      state.leases = [...state.leases.filter((l) => l.scope !== scope), lease]
      return { granted: true, lease }
    },
    release: async (scope) => { state.leases = state.leases.filter((l) => !(l.holder.self && l.scope === scope)) },
    // The SDK's own `reconfirm`: through `store.acquire`, which the dispatch's queue replaces.
    reconfirm: async (scope) => {
      const mine = state.leases.find((l) => l.holder.self && l.scope === scope)
      if (mine) return { granted: true, lease: mine }
      const other = heldByOther(scope)
      if (other) return { granted: false, reason: 'held', holder: other.holder }
      return store.acquire(scope)
    },
  }
  const kit = {
    kitLeases: () => store,
    colourOf: (principal, color) => color ?? `colour-of-${principal}`,
    withObjectLease: async (_host, scope, edit) => {
      const known = store.heldByOther(scope)
      const outcome = known ? { granted: false, reason: 'held', holder: known.holder } : await store.acquire(scope)
      if (!outcome.granted) {
        if (outcome.reason === 'unavailable') notices.push({ level: 'warning', title: 'sdk unavailable' })
        return outcome
      }
      try { await edit(); return outcome } finally { await store.release(scope) }
    },
  }
  const uninstall = installLeases(store)
  return { host, kit, state, notices, uninstall }
}

/** An engine that records what reaches it; `plan` answers `collaborationScopes` (or throws). */
function fakeSession(plan) {
  const sent = []
  const session = {
    doc: { invoke: async (_method, request) => JSON.stringify(plan(JSON.parse(request))) },
    run: async (command) => { sent.push(command); return { ran: command } },
    tool: async (name, args) => {
      sent.push(name === 'pointer' ? JSON.parse(args[0]).action : `${name} ${args[0]}`)
      return { sent: sent.at(-1) }
    },
  }
  return { session, sent }
}

const pointer = (dispatch, action) => dispatch.tool('pointer', [JSON.stringify({ action, x: 10, y: 10, zoom: 1 })])

function setup(plan = (request) => (request.pointer?.action === 'down' || request.command ? [SHAPE] : [])) {
  const fake = fakeHost()
  const { session, sent } = fakeSession(plan)
  const dispatch = leaseDispatch(fake.host, session, () => false, gestureState(), t, fake.kit)
  return { ...fake, dispatch, sent }
}

/** The lease expired while the connection was down: the host's list no longer has it. */
const expire = (state) => { state.leases = state.leases.filter((l) => !l.holder.self) }

test('a drag whose lease is still held commits at the release', async () => {
  const { dispatch, sent, notices, state } = setup()
  await pointer(dispatch, 'down')
  await pointer(dispatch, 'drag')
  await pointer(dispatch, 'up')
  assert.deepEqual(sent, ['down', 'drag', 'up'])
  assert.deepEqual(notices, [])
  assert.deepEqual(state.leases, [], 'the gesture gives its lease back')
})

test('a drag whose lease another person took meanwhile is dropped, and the person is told who', async () => {
  const { dispatch, sent, notices, state } = setup()
  await pointer(dispatch, 'down')
  await pointer(dispatch, 'drag')
  expire(state)
  state.leases.push({ scope: SHAPE, holder: ANN })
  await pointer(dispatch, 'up')
  assert.deepEqual(sent, ['down', 'drag', 'toolKey Escape'], 'the release never reaches the engine')
  assert.deepEqual(notices, [{ level: 'info', title: 'leaseHeld Ann', color: '#bd4776' }])
})

test('a drag whose host cannot be reached at the release is dropped with a warning, not answered from the held grant', async () => {
  const { dispatch, sent, notices, state } = setup()
  await pointer(dispatch, 'down')
  expire(state)
  state.reachable = false
  await pointer(dispatch, 'up')
  assert.deepEqual(sent, ['down', 'toolKey Escape'])
  assert.deepEqual(notices, [{ level: 'warning', title: 'leaseUnreachable' }])
})

test('a lease that expired but nobody took is asked for again, and the drag commits', async () => {
  const { dispatch, sent, notices, state } = setup()
  await pointer(dispatch, 'down')
  expire(state)
  const before = state.asked.length
  await pointer(dispatch, 'up')
  assert.deepEqual(sent, ['down', 'up'])
  assert.deepEqual(notices, [])
  assert.equal(state.asked.length, before + 1, 'the release asked the host again')
})

test('a command run inside a gesture that holds its lease does not wait on itself', async () => {
  const { dispatch, sent } = setup()
  await pointer(dispatch, 'down')
  const answer = await Promise.race([dispatch.run('shape.fill', {}), new Promise((resolve) => setTimeout(() => resolve('stuck'), 500))])
  assert.deepEqual(answer, { ran: 'shape.fill' })
  await pointer(dispatch, 'up')
  assert.deepEqual(sent, ['down', 'shape.fill', 'up'])
})

test('an edit whose leases cannot be planned is refused with a notice (command, press and key)', async () => {
  const { dispatch, sent, notices, state } = setup(() => { throw new Error('planning copy failed') })
  assert.equal(await dispatch.run('shape.fill', {}), null)
  await pointer(dispatch, 'down')
  await pointer(dispatch, 'drag')
  await pointer(dispatch, 'up')
  await dispatch.tool('toolKey', ['Delete', '{}', 1])
  assert.deepEqual(sent, [], 'nothing reached the engine')
  assert.equal(notices.length, 3, 'the command, the press and the key each say so')
  assert(notices.every((notice) => notice.level === 'warning' && notice.title === 'leasePlanFailed'))
  assert.deepEqual(state.asked, [])
})

test('a command refused because the host cannot be reached says so', async () => {
  const { dispatch, sent, notices, state } = setup()
  state.reachable = false
  assert.equal(await dispatch.run('shape.fill', {}), null)
  assert.deepEqual(sent, [])
  assert.deepEqual(notices, [{ level: 'warning', title: 'sdk unavailable' }])
})

// The shared comments panel runs these itself: what it is answered counts as written, so it clears
// the field and tells the people the words mention. `cancelled` says the person was told why already.
test('a comment that could not take its lease is rejected as cancelled, never answered as written', async () => {
  const { dispatch, sent, notices, state } = setup()
  state.leases.push({ scope: SHAPE, holder: ANN })
  for (const command of ['comment.reply', 'comment.edit']) {
    await assert.rejects(dispatch.run(command, { id: 'comment:1', body: 'Words' }), (error) => error.data.reason === 'cancelled' && error.message === 'leasePlanFailed')
  }
  assert.equal(await dispatch.run('comment.resolve', { id: 'thread:1' }), null, 'a command without words answers null, as every other')
  state.leases = []
  assert.deepEqual(await dispatch.run('comment.reply', { id: 'comment:1', body: 'Words' }), { ran: 'comment.reply' })
  assert.deepEqual(sent, ['comment.reply'], 'only the granted one reached the engine')
  assert.deepEqual(notices, [])
})

test('a comment whose leases cannot be planned, or whose host cannot be reached, is rejected once the person was told', async () => {
  const failed = setup(() => { throw new Error('planning copy failed') })
  await assert.rejects(failed.dispatch.run('comment.add', { body: 'Words' }), (error) => error.data.reason === 'cancelled')
  assert.deepEqual(failed.notices, [{ level: 'warning', title: 'leasePlanFailed' }])
  const away = setup()
  away.state.reachable = false
  await assert.rejects(away.dispatch.run('comment.edit', { id: 'comment:1', body: 'Words' }), (error) => error.data.reason === 'cancelled')
  assert.deepEqual(away.notices, [{ level: 'warning', title: 'sdk unavailable' }])
  assert.deepEqual([...failed.sent, ...away.sent], [])
})

test("an agent's step takes the leases planned for it, and the whole document when they cannot be planned", async () => {
  const asked = []
  const planned = fakeSession((request) => { asked.push(request); return [SHAPE] }).session.doc
  assert.equal(await agentScopeFor(planned, 'comment.edit', { id: 'comment:1', body: 'Words' }), SHAPE)
  assert.deepEqual(asked, [{ command: 'comment.edit', params: { id: 'comment:1', body: 'Words' } }])
  const none = fakeSession(() => []).session.doc
  assert.equal(await agentScopeFor(none, 'slide.inspect', {}), null)
  const failing = fakeSession(() => { throw new Error('planning copy failed') }).session.doc
  assert.equal(await agentScopeFor(failing, 'shape.fill', {}), '*')
})

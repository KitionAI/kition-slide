// Every word the engine gives for an effect's option, every effect, transition and sound has its
// name in each language: the menus show names, never the engine's words.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'

const read = (path) => readFileSync(new URL(path, import.meta.url), 'utf8')
const model = read('../../crates/engine/model/src/anim.rs')
/** The entries of a gallery in the engine's model: `[id, option words]`, with its class where it has one. */
function gallery(name) {
  const text = model.slice(model.indexOf(`pub static ${name}`))
  const body = text.slice(text.indexOf('= &[') + 4, text.indexOf('\n];'))
  return [...body.matchAll(/\(\s*"(\w+)",\s*"[^"]*",\s*(?:AnimClass::(\w+)|"[^"]*"),[^&]*&\[([^\]]*)\]/g)].map(([, id, category, options]) => ({ id, category: category?.toLowerCase(), options: [...options.matchAll(/"(\w*)"/g)].map(([, word]) => word) }))
}
const animations = gallery('ANIMATIONS')
const transitions = gallery('TRANSITIONS')
const sounds = [...read('../../crates/engine/engine/src/sounds.rs').match(/pub const SOUNDS[^=]*= \[([^\]]*)\]/)[1].matchAll(/"(\w+)"/g)].map(([, name]) => name)
// The names go through this function; it is read here as the editor has it.
const names = read('motion.ts')
const optionName = new Function(`${names.slice(names.indexOf('const SIDES'), names.indexOf('/** What an animation is of')).replace('/** The name of', '// ').replace(/^export /gm, '').replace(/\(t: Strings, effect: string, category: string, option: string\): string/, '(t, effect, category, option)').replace(/^\/\/ .*$/gm, '')}; return optionName`)()

for (const locale of ['en-US', 'zh-CN']) {
  test(`the motion menus have a name for everything in ${locale}`, () => {
    const strings = JSON.parse(read(`i18n/locales/${locale}/motion.json`))
    const missing = []
    const t = (key) => {
      if (!strings[key]) missing.push(key)
      return strings[key] ?? key
    }
    assert(animations.length >= 78 && transitions.length >= 49 && sounds.length === 16, `${animations.length} effects, ${transitions.length} transitions, ${sounds.length} sounds read`)
    for (const { id, category, options } of animations) {
      t(`animation.${id}`)
      const shown = options.map((option) => optionName(t, id, category, option))
      assert.equal(new Set(shown).size, options.length, `${id}: its options have different names (${shown.join(', ')})`)
    }
    for (const { id, options } of transitions) {
      t(`transition.${id}`)
      const shown = options.map((option) => optionName(t, id, 'transition', option))
      assert.equal(new Set(shown).size, options.length, `${id}: its options have different names (${shown.join(', ')})`)
    }
    for (const name of sounds) t(`sound.${name}`)
    assert.deepEqual(missing, [])
  })
}

test('the menu lists the engine\'s sounds', () => {
  const listed = [...names.match(/export const SOUNDS = \[([^\]]*)\]/)[1].matchAll(/'(\w+)'/g)].map(([, name]) => name)
  assert.deepEqual(listed, sounds)
})

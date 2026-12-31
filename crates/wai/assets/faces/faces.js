// The page generate.sh runs: twelve faces, each with a still per mood and a loop of it at work.
import { Actor, makeRenderer } from 'renderer/avatar/actor'

// Shape, colour and eyes are the renderer's numbers (its src/lib/library.ts). Of two faces with one
// shape, the second has other eyes.
const glass = (shape, color, eyes = 4) => ({ style: 'glass', shape, color, eyes, refraction: 65, fabric: 1, trim: 0 })
const satin = (shape, color, trim) => ({ style: 'satin', shape, color, eyes: 4, refraction: 65, fabric: 1, trim })
const looks = {
  atlas: glass(3, 0, 0),
  jade: glass(2, 2),
  violeta: glass(0, 1),
  pessego: glass(4, 3),
  quill: satin(2, 0, 0),
  echo: satin(0, 1, 0),
  nevoa: satin(3, 2, 0),
  star: glass(1, 4),
  nautilus: satin(1, 3, 1),
  bell: satin(4, 4, 1),
  lagoon: glass(0, 5, 1),
  // Smaller than the rest, or its tip leaves the picture.
  orchid: { ...glass(2, 6, 1), zoom: 1 },
}
const moods = ['idle', 'work', 'ask', 'done', 'error']
const STILL = 128
const FRAME = 96
const FRAMES = 16

const canvas = document.createElement('canvas')
canvas.width = canvas.height = STILL
const renderer = makeRenderer(canvas)
if (!renderer) throw new Error('no WebGL')

const lines = []
function picture(width, height, draw, name, quality) {
  const flat = document.createElement('canvas')
  flat.width = width
  flat.height = height
  draw(flat.getContext('2d'))
  lines.push(`${name} ${flat.toDataURL('image/webp', quality).split(',')[1]}`)
}

// A moving actor is drawn smaller than a still one: here both have the size of the still.
function cast(look, mood, still) {
  const actor = new Actor(look, mood, still)
  actor.camera.zoom = look.zoom ?? 1.06
  actor.camera.updateProjectionMatrix()
  return actor
}

for (const [name, look] of Object.entries(looks)) {
  for (const mood of moods) {
    const actor = cast(look, mood, true)
    actor.frame(renderer, canvas, 0, mood, [0, 0], true)
    picture(STILL, STILL, (to) => to.drawImage(canvas, 0, 0), `${name}_${mood}`, 0.86)
    actor.dispose()
  }

  // The actor's motions share no period, so sixteen frames of its time jump at the end. Instead its
  // time goes to and fro, and that of its surface a quarter of the loop behind: a closed path with
  // sixteen different frames. In the middle every motion is at its start, and no blink is near.
  const middle = 400 * Math.PI
  const reach = 0.36
  let surface = middle
  const actor = cast(look, 'work', false)
  const stage = {
    render(scene, camera) {
      // The eyes too have the still's size.
      const between = actor.eyes[0].position.clone().lerp(actor.eyes[1].position, 0.5)
      for (const eye of actor.eyes) {
        eye.position.sub(between).multiplyScalar(1.18).add(between)
        eye.scale.multiplyScalar(1.18)
      }
      for (const material of [actor.shell, actor.inside]) material.uniforms.clock.value = surface
      renderer.render(scene, camera)
    },
  }
  const strip = (to) => {
    for (let i = 0; i < FRAMES; i++) {
      const turn = (2 * Math.PI * i) / FRAMES
      actor.clock = middle - reach * Math.cos(turn)
      surface = middle + reach * Math.sin(turn)
      actor.frame(stage, canvas, 0, 'work', [0, 0], false)
      to.drawImage(canvas, i * FRAME, 0, FRAME, FRAME)
    }
  }
  picture(FRAMES * FRAME, FRAME, strip, `${name}_strip`, 0.8)
  actor.dispose()
}
document.body.textContent = `\n${lines.join('\n')}\n${lines.length} pictures\n`

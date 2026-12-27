"use strict";
// The backgrounds that come with Dust. They are ready pictures, so that choosing one costs nothing, also without a graphics card.
const SCENES = {
  silk: [tr("Silk")],
  ember: [tr("Ember")],
  velvet: [tr("Velvet")],
  dunes: [tr("Dunes")],
  mist: [tr("Misty hills")],
  aurora: [tr("Northern lights")],
  nebula: [tr("Stardust")],
  marble: [tr("Black marble")],
};
const sceneOf = name => `scenes/${name}.webp`;
const samplesOf = () => Object.keys(SCENES).map(name => `scenes/${name}-small.webp`);

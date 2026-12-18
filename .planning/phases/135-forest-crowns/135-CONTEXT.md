# Phase 135: forest crowns (context)

Goal: forest cards less flat. Crowns are leaf and needle cards of one texture and one tint, lit only by their bent normals, so a hillside reads as a flat dark mass.

Decision: crown depth in the card's UV (cards near the crown centre sample a darker band of a graded leaf and needle texture, outer cards a lighter one: self-shadowing baked into the card, consistent with the sun because it is only a multiplier on the lit result), more varied card sizes and tilts, and tint variants per tree (items of a batch split across tinted materials that share the texture).

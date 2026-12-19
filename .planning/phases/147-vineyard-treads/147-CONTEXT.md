# Phase 147: vineyard treads (context)

Goal (VIN-02): fill the empty terrace spots, rows along the contours, alpha-cut leaves, visible wires, a close-up in the gallery.

Decision: `vine_rows` samples a fine grid, takes the contour from the gradient averaged over 3 m and keeps a 5 m row only on a level tread; `Surface::VineLeaf` with a cut-out leaf texture (`alpha_cutoff` 0.5); smaller denser cards, thicker wires; shot `vineyard-close`. ADR-0141.

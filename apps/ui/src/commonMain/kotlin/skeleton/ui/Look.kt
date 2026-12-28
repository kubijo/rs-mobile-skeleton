package skeleton.ui

import skeleton.core.Appearance

/**
 * What a platform draws outside the view has to match: the [appearance] the person chose, and
 * whether the view comes out dark right now at its top edge and at its bottom one, where the system
 * draws its clock and its buttons over it.
 */
data class Look(val appearance: Appearance, val darkTop: Boolean, val darkBottom: Boolean)

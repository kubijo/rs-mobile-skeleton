package skeleton.core

import kotlin.jvm.JvmInline

// The core's own types, as Kotlin sees them.
// The core says what each is, and its `uniffi.toml`
// says how the bindings make and read it.

@JvmInline value class UtcOffset(val seconds: Int)

@JvmInline value class GlyphName(val text: String)

@JvmInline value class ScreenLink(val text: String)

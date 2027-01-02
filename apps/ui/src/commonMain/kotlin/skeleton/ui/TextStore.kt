package skeleton.ui

/** Keeps one piece of text on the device, which only the core reads. */
interface TextStore {
    /** The text last saved, or `null` if nothing has been. */
    fun load(): String?

    fun save(text: String)
}

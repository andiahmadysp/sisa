package app.sisa.tracker.ui.components

import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.input.OffsetMapping
import androidx.compose.ui.text.input.TransformedText
import androidx.compose.ui.text.input.VisualTransformation

/** Plain digits from anything typed or pasted, "2,500,000" and "2.500.000" included. */
fun amountDigits(raw: String): String = raw.filter { it in '0'..'9' }.take(11)

/** Shows plain digits as `2,500,000`, the way amounts look everywhere else. The value stays plain digits. */
object ThousandsSeparators : VisualTransformation {
    override fun filter(text: AnnotatedString): TransformedText {
        val digits = text.text
        val grouped = buildString {
            digits.forEachIndexed { index, digit ->
                if (index > 0 && (digits.length - index) % 3 == 0) append(',')
                append(digit)
            }
        }
        val mapping = object : OffsetMapping {
            override fun originalToTransformed(offset: Int): Int =
                offset + (1 until offset).count { (digits.length - it) % 3 == 0 }

            override fun transformedToOriginal(offset: Int): Int = grouped.take(offset).count { it != ',' }
        }
        return TransformedText(AnnotatedString(grouped), mapping)
    }
}

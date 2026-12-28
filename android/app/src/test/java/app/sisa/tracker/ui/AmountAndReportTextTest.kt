package app.sisa.tracker.ui

import androidx.compose.ui.text.AnnotatedString
import app.sisa.tracker.ui.components.ThousandsSeparators
import app.sisa.tracker.ui.components.amountDigits
import app.sisa.tracker.ui.screens.bufferOptionIndex
import app.sisa.tracker.ui.screens.formatFixedBillStatus
import app.sisa.tracker.ui.screens.recurringChargeDate
import app.sisa.tracker.ui.screens.reportSentence
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import uniffi.sisa_core.CategoryTotal
import uniffi.sisa_core.RecurringRule
import java.time.LocalDate

class AmountAndReportTextTest {
    @Test
    fun amountsAreGroupedAndTheCursorStaysOnTheSameDigit() {
        for ((digits, shown) in mapOf("" to "", "5" to "5", "500" to "500", "2500000" to "2,500,000")) {
            val result = ThousandsSeparators.filter(AnnotatedString(digits))
            assertEquals(shown, result.text.text)
            for (offset in 0..digits.length) {
                val there = result.offsetMapping.originalToTransformed(offset)
                assertEquals(digits.take(offset), shown.take(there).replace(",", ""))
                assertEquals(offset, result.offsetMapping.transformedToOriginal(there))
            }
            assertEquals(shown.length, result.offsetMapping.originalToTransformed(digits.length))
        }
        assertEquals("2500000", amountDigits("Rp2.500.000"))
    }

    @Test
    fun sentenceOnlySaysWhatTheNumbersShow() {
        fun sentence(vararg parts: Pair<String, Long>) = reportSentence(
            parts.sumOf { it.second },
            parts.map { (code, amount) -> CategoryTotal(code, code.replaceFirstChar(Char::uppercase), amount, "") },
        )
        assertNull(sentence())
        assertEquals("All of it was *coffee*", sentence("coffee" to 10))
        assertEquals("More than half was *bills*", sentence("bills" to 60, "coffee" to 40))
        assertEquals("Mostly *bills* and *coffee*", sentence("bills" to 40, "coffee" to 30, "meals" to 30))
        assertEquals(
            "The biggest was *bills*, then *coffee*",
            sentence("bills" to 25, "coffee" to 25, "meals" to 25, "snacks" to 25),
        )
        assertNull(sentence("uncategorized" to 10))
        assertNull(sentence("uncategorized" to 80, "coffee" to 20))
    }

    @Test
    fun bufferOptionIndexPreservesZeroTenAndTwenty() {
        assertEquals(0, bufferOptionIndex(0))
        assertEquals(1, bufferOptionIndex(10))
        assertEquals(2, bufferOptionIndex(20))
        assertEquals(1, bufferOptionIndex(-5))
        assertEquals(1, bufferOptionIndex(15))
    }

    @Test
    fun fixedBillStatusMatchesCycleChargeDate() {
        fun mkRule(day: Int, active: Boolean = true) = RecurringRule(
            id = "r1",
            userId = "u1",
            name = "Kos",
            amount = 750_000L,
            dayOfMonth = day,
            categoryId = "bills",
            isActive = active,
            effectiveFrom = "2026-12-01",
            effectiveUntil = null,
            updatedAt = "2026-12-01T00:00:00Z",
            deletedAt = null,
        )
        assertEquals("Charged today · Every 28th", formatFixedBillStatus(mkRule(28), 25, "2026-12-28"))
        assertEquals("Charged 26 Dec · Every 26th", formatFixedBillStatus(mkRule(26), 25, "2026-12-28"))
        assertEquals("Due 1 Jan · Every 1st", formatFixedBillStatus(mkRule(1), 25, "2026-12-28"))
        assertEquals("Paused · Every 28th", formatFixedBillStatus(mkRule(28, false), 25, "2026-12-28"))
        assertEquals(
            LocalDate.of(2027, 3, 29),
            recurringChargeDate(LocalDate.of(2027, 2, 28), LocalDate.of(2027, 3, 30), 31, 29),
        )
    }
}

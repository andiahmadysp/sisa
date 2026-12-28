package app.sisa.tracker.ui.theme

import java.util.concurrent.ConcurrentHashMap
import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.unit.dp

@Immutable
data class CategoryLook(
    val code: String,
    val label: String,
    val pathData: String,
    val bg: Color,
    val fg: Color,
) {
    val icon: ImageVector by lazy(LazyThreadSafetyMode.PUBLICATION) { strokeVector(pathData, 2f) }
}

object SisaCategories {
    val Meals = CategoryLook(
        "meal", "Meals",
        "M7 3v7a2 2 0 0 0 4 0V3M9 12v9M17 3c-2 1.5-3 4-3 7h3v11",
        SisaCategoryColors.MealsBg, SisaCategoryColors.MealsFg,
    )
    val Snacks = CategoryLook(
        "snack", "Snacks",
        "M12 3a9 9 0 1 0 9 9 4 4 0 0 1-4-4 4 4 0 0 1-5-5ZM8.5 10h.1M9 15h.1M14 14.5h.1",
        SisaCategoryColors.SnacksBg, SisaCategoryColors.SnacksFg,
    )
    val Coffee = CategoryLook(
        "coffee", "Coffee",
        "M5 9h11v5a5 5 0 0 1-5 5h-1a5 5 0 0 1-5-5ZM16 11h1.5a2.5 2.5 0 0 1 0 5H16M8 3v3M12 3v3",
        SisaCategoryColors.CoffeeBg, SisaCategoryColors.CoffeeFg,
    )
    val Groceries = CategoryLook(
        "groceries", "Groceries",
        "M4 10h16l-1.5 8.5a2 2 0 0 1-2 1.5h-9a2 2 0 0 1-2-1.5ZM8 10l3-6M16 10l-3-6",
        SisaCategoryColors.GroceriesBg, SisaCategoryColors.GroceriesFg,
    )
    val Shopping = CategoryLook(
        "shopping", "Shopping",
        "M6 8h12l1 12H5ZM9 10V7a3 3 0 0 1 6 0v3",
        SisaCategoryColors.ShoppingBg, SisaCategoryColors.ShoppingFg,
    )
    val PersonalCare = CategoryLook(
        "personal_care", "Personal care",
        "M7 5a2.5 2.5 0 1 0 .1 0M7 14a2.5 2.5 0 1 0 .1 0M9 9l11 8M9 15l11-8",
        SisaCategoryColors.PersonalCareBg, SisaCategoryColors.PersonalCareFg,
    )
    val Health = CategoryLook(
        "health", "Health",
        "M9 4h6v5h5v6h-5v5H9v-5H4V9h5Z",
        SisaCategoryColors.HealthBg, SisaCategoryColors.HealthFg,
    )
    val Transport = CategoryLook(
        "transport", "Transport",
        "M5 17V6a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v11ZM5 11h14M8 17v3M16 17v3M8.5 14h.1M15.5 14h.1",
        SisaCategoryColors.TransportBg, SisaCategoryColors.TransportFg,
    )
    val Bills = CategoryLook(
        "bills", "Bills",
        "M6 3h12v18l-3-2-3 2-3-2-3 2ZM9 8h6M9 12h6",
        SisaCategoryColors.BillsBg, SisaCategoryColors.BillsFg,
    )
    val Subscriptions = CategoryLook(
        "subscription", "Subscriptions",
        "M4 11a8 8 0 0 1 14-4l2 2M20 4v5h-5M20 13a8 8 0 0 1-14 4l-2-2M4 20v-5h5",
        SisaCategoryColors.SubscriptionsBg, SisaCategoryColors.SubscriptionsFg,
    )
    val Entertainment = CategoryLook(
        "entertainment", "Entertainment",
        "M3 7h18v3a2 2 0 0 0 0 4v3H3v-3a2 2 0 0 0 0-4ZM14 7v10",
        SisaCategoryColors.EntertainmentBg, SisaCategoryColors.EntertainmentFg,
    )
    val Transfer = CategoryLook(
        "transfer", "Transfer",
        "M4 8h15l-4-4M20 16H5l4 4",
        SisaCategoryColors.TransferBg, SisaCategoryColors.TransferFg,
    )
    val Other = CategoryLook(
        "other", "Other",
        "M6 12h.1M12 12h.1M18 12h.1",
        SisaCategoryColors.OtherBg, SisaCategoryColors.OtherFg,
    )

    /** Entries without a category. Same code as `UNCATEGORIZED` in core; filter only, never saved. */
    val Uncategorized = Other.copy(code = "uncategorized", label = "No category")

    val all: List<CategoryLook> = listOf(
        Meals, Snacks, Coffee, Groceries, Shopping, PersonalCare,
        Health, Transport, Bills, Subscriptions, Entertainment, Transfer,
    )

    private val byCode: Map<String, CategoryLook> = (all + Uncategorized).associateBy { it.code }

    fun look(code: String?): CategoryLook =
        if (code == null) Other else (byCode[code] ?: Other)
}

object SisaGlyphs {
    const val Sliders = "M4 7h9M17 7h3M4 17h3M11 17h9M15 5a2 2 0 1 0 .1 0M9 15a2 2 0 1 0 .1 0"
    const val Chevron = "m9 6 6 6-6 6"
    const val ChevronLeft = "m15 6-6 6 6 6"
    const val ChevronDown = "m6 9 6 6 6-6"
    const val Back = "M20 12H5M11 6l-6 6 6 6"
    const val Drop = "M12 3s6.5 6.8 6.5 11.2a6.5 6.5 0 0 1-13 0C5.5 9.8 12 3 12 3Z"
    const val Warning = "M12 4 2.8 19.5h18.4ZM12 10v4.5M12 17.2v.1"
    const val Mic = "M12 3a3 3 0 0 1 3 3v5a3 3 0 0 1-6 0V6a3 3 0 0 1 3-3ZM5.5 11.5a6.5 6.5 0 0 0 13 0M12 18v3"
    const val MicOff = "M2 2l20 20M9 9v2a3 3 0 0 0 5.12 2.12M15 9.34V6a3 3 0 0 0-5.94-.6M17 16.95A7 7 0 0 1 5 12m14 0a7 7 0 0 1-.11 1.23M12 19v3"
    const val Send = "M12 19V5M5.5 11.5 12 5l6.5 6.5"
    const val Stop = "M8 8h8v8H8Z"
    const val Estimate = "M5 17l4-4 3 3 6-7M15 9h3v3"
    const val Search = "M11 19a8 8 0 1 0 0-16 8 8 0 0 0 0 16ZM21 21l-4.35-4.35"
    const val Close = "M18 6 6 18M6 6l12 12"
    const val Filter = "M4 6h16l-6 7v5l-4 2v-7Z"
    const val Export = "M12 4v11M7.5 10.5 12 15l4.5-4.5M5 19.5h14"
    const val ViewByDay = "M5 5h14v14H5ZM8 3v4M16 3v4M5 10h14"
    const val ViewByName = "M4 7h11M4 12h16M4 17h8"
    val EstimateIcon: ImageVector by lazy(LazyThreadSafetyMode.PUBLICATION) { strokeVector(Estimate, 2f) }
}

private val iconCache = ConcurrentHashMap<String, ImageVector>()

fun strokeVector(pathData: String, strokeWidth: Float = 2f): ImageVector {
    val key = "$pathData@$strokeWidth"
    return iconCache.getOrPut(key) {
        ImageVector.Builder(
            name = key,
            defaultWidth = 24.dp,
            defaultHeight = 24.dp,
            viewportWidth = 24f,
            viewportHeight = 24f,
        ).apply {
            addPath(
                pathData = androidx.compose.ui.graphics.vector.PathParser().parsePathString(pathData).toNodes(),
                fill = null,
                stroke = SolidColor(Color.Black),
                strokeLineWidth = strokeWidth,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            )
        }.build()
    }
}

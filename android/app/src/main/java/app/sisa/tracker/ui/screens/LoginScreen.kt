package app.sisa.tracker.ui.screens

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.sisa.tracker.ui.components.SisaDropLogo
import app.sisa.tracker.ui.theme.BricolageGrotesque
import app.sisa.tracker.ui.theme.PlusJakartaSans
import app.sisa.tracker.ui.theme.SisaRadii
import app.sisa.tracker.ui.theme.SisaThemeTokens

@Composable
fun LoginScreen(
    initialServerUrl: String,
    isLoading: Boolean,
    errorMessage: String?,
    onSignIn: (serverUrl: String, username: String, password: String) -> Unit,
    onContinueOffline: () -> Unit,
) {
    val colors = SisaThemeTokens.colors
    var username by rememberSaveable { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var serverUrl by rememberSaveable { mutableStateOf(initialServerUrl) }
    var showServerField by remember { mutableStateOf(false) }

    Column(
        verticalArrangement = Arrangement.Center,
        modifier = Modifier
            .fillMaxSize()
            .background(colors.paper)
            .systemBarsPadding()
            .imePadding()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 24.dp, vertical = 32.dp),
    ) {
        SisaDropLogo()

        Spacer(modifier = Modifier.height(12.dp))

        Text(
            text = "Sisa",
            fontFamily = BricolageGrotesque,
            fontWeight = FontWeight.ExtraBold,
            fontSize = 48.sp,
            lineHeight = 52.sp,
            color = colors.ink,
        )

        Spacer(modifier = Modifier.height(4.dp))

        Text(
            text = "See what is left before you spend it.",
            fontFamily = PlusJakartaSans,
            fontWeight = FontWeight.Medium,
            fontSize = 16.sp,
            color = colors.muted,
        )

        Spacer(modifier = Modifier.height(24.dp))

        LoginField(
            label = "Username",
            value = username,
            onValueChange = { username = it },
            imeAction = ImeAction.Next,
            keyboardType = KeyboardType.Text,
        )

        Spacer(modifier = Modifier.height(12.dp))

        LoginField(
            label = "Password",
            value = password,
            onValueChange = { password = it },
            isPassword = true,
            imeAction = ImeAction.Done,
            keyboardType = KeyboardType.Password,
            onDone = {
                if (!isLoading && username.isNotBlank() && password.isNotBlank()) {
                    onSignIn(serverUrl, username, password)
                }
            },
        )

        AnimatedVisibility(visible = showServerField) {
            Column {
                Spacer(modifier = Modifier.height(12.dp))
                LoginField(
                    label = "Server URL",
                    value = serverUrl,
                    onValueChange = { serverUrl = it },
                    placeholder = "https://sisa.example.com",
                    imeAction = ImeAction.Done,
                    keyboardType = KeyboardType.Uri,
                )
            }
        }

        if (!errorMessage.isNullOrBlank()) {
            Spacer(modifier = Modifier.height(8.dp))
            Text(
                text = errorMessage,
                fontFamily = PlusJakartaSans,
                fontWeight = FontWeight.Medium,
                fontSize = 14.sp,
                color = colors.over,
            )
        }

        Spacer(modifier = Modifier.height(16.dp))

        Button(
            onClick = { onSignIn(serverUrl, username, password) },
            enabled = !isLoading && username.isNotBlank() && password.isNotBlank(),
            shape = RoundedCornerShape(SisaRadii.Button),
            colors = ButtonDefaults.buttonColors(
                containerColor = colors.primary,
                contentColor = colors.onPrimary,
            ),
            modifier = Modifier
                .fillMaxWidth()
                .height(56.dp),
        ) {
            Text(
                text = if (isLoading) "Signing in…" else "Sign in",
                fontFamily = PlusJakartaSans,
                fontWeight = FontWeight.Bold,
                fontSize = 16.sp,
            )
        }

        Spacer(modifier = Modifier.height(16.dp))

        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(
                text = if (showServerField) "Hide server URL" else "Set server URL",
                fontFamily = PlusJakartaSans,
                fontWeight = FontWeight.SemiBold,
                fontSize = 13.sp,
                color = colors.barOk,
                modifier = Modifier
                    .height(48.dp)
                    .clickable { showServerField = !showServerField }
                    .padding(vertical = 14.dp),
            )
            Text(
                text = "Use offline on this phone",
                fontFamily = PlusJakartaSans,
                fontWeight = FontWeight.SemiBold,
                fontSize = 13.sp,
                color = colors.muted,
                modifier = Modifier
                    .height(48.dp)
                    .clickable { onContinueOffline() }
                    .padding(vertical = 14.dp),
            )
        }
    }
}

@Composable
private fun LoginField(
    label: String,
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String = "",
    isPassword: Boolean = false,
    imeAction: ImeAction = ImeAction.Next,
    keyboardType: KeyboardType = KeyboardType.Text,
    onDone: (() -> Unit)? = null,
) {
    val colors = SisaThemeTokens.colors
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(
            text = label,
            fontFamily = PlusJakartaSans,
            fontWeight = FontWeight.Bold,
            fontSize = 13.sp,
            color = colors.ink,
        )
        BasicTextField(
            value = value,
            onValueChange = onValueChange,
            singleLine = true,
            textStyle = TextStyle(
                fontFamily = PlusJakartaSans,
                fontWeight = FontWeight.Medium,
                fontSize = 16.sp,
                color = colors.ink,
            ),
            cursorBrush = SolidColor(colors.barOk),
            visualTransformation = if (isPassword) {
                PasswordVisualTransformation()
            } else {
                androidx.compose.ui.text.input.VisualTransformation.None
            },
            keyboardOptions = KeyboardOptions(
                keyboardType = keyboardType,
                imeAction = imeAction,
                autoCorrectEnabled = false,
            ),
            keyboardActions = KeyboardActions(
                onDone = { onDone?.invoke() },
            ),
            decorationBox = { inner ->
                androidx.compose.foundation.layout.Box(
                    contentAlignment = androidx.compose.ui.Alignment.CenterStart,
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(56.dp)
                        .clip(RoundedCornerShape(SisaRadii.Button))
                        .background(colors.card)
                        .padding(horizontal = 18.dp),
                ) {
                    if (value.isEmpty() && placeholder.isNotEmpty()) {
                        Text(
                            text = placeholder,
                            fontFamily = PlusJakartaSans,
                            fontSize = 16.sp,
                            color = colors.muted,
                        )
                    }
                    inner()
                }
            },
        )
    }
}

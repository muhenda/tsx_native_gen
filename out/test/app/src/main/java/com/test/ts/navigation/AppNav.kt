package com.test.ts.navigation

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import com.test.ts.screens.*

@Composable
private fun Page(currentRoute: String, navigate: (String) -> Unit) {
    when {
            currentRoute == "login_page" -> LoginPage(onNavigate = navigate)
            else -> LoginPage(onNavigate = navigate)
    }
}

@Composable
fun AppNav() {
    var currentRoute by remember { mutableStateOf("login_page") }
    val navigate: (String) -> Unit = { target ->
        currentRoute = target.substringBefore('?').substringBefore('#').trim('/').ifEmpty { "home" }
    }
    BackHandler(enabled = currentRoute != "login_page") { currentRoute = "login_page" }

    Scaffold { innerPadding ->
        Column(modifier = Modifier.padding(innerPadding)) {
            key(currentRoute) {
        Column(modifier = Modifier.verticalScroll(rememberScrollState())) { Page(currentRoute, navigate) }
            }
        }
    }
}

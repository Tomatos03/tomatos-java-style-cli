class A {
    SecurityWebFilterChain f() {
        return http
                .csrf(ServerHttpSecurity.CsrfSpec::disable)
                .logout(ServerHttpSecurity.LogoutSpec::disable)
                .addFilterBefore(
                        jwtAuthenticationWebFilter,
                        SecurityWebFiltersOrder.AUTHENTICATION
                )
                .build();
    }

    SecurityWebFilterChain g() {
        return http
                .csrf(ServerHttpSecurity.CsrfSpec::disable)
                .logout(ServerHttpSecurity.LogoutSpec::disable)
                .addFilterBefore(
                        SomeExtremelyLongPrefixClass.SomeExtremelyLongConstantNameVariant
                )
                .build();
    }

    SecurityWebFilterChain h() {
        return http.csrf(ServerHttpSecurity.CsrfSpec::disable)
                   .logout(ServerHttpSecurity.LogoutSpec::disable)
                   .addFilterBefore(SecurityWebFiltersOrder.AUTHENTICATION)
                   .build();
    }
}

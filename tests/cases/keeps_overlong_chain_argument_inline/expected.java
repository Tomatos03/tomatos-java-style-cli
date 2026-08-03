class A {
    SecurityWebFilterChain f() {
        return http
                .csrf(ServerHttpSecurity.CsrfSpec::disable)
                .logout(ServerHttpSecurity.LogoutSpec::disable)
                .addFilterBefore(
                        SomeExtremelyLongPrefixClass.SomeExtremelyLongConstantNameVariantThatIsReallyQuiteLongIndeedAndLonger
                )
                .build();
    }

    SecurityWebFilterChain g() {
        return http
                .csrf(ServerHttpSecurity.CsrfSpec::disable)
                .logout(ServerHttpSecurity.LogoutSpec::disable)
                .addFilterBefore(
                        SomeExtremelyLongPrefixClass.SomeExtremelyLongConstantNameVariantThatIsReallyQuiteLongIndeedAndLonger
                )
                .build();
    }

    SecurityWebFilterChain h() {
        return http
                .csrf(ServerHttpSecurity.CsrfSpec::disable)
                .logout(ServerHttpSecurity.LogoutSpec::disable)
                .addFilterBefore(
                        SomeExtremelyLongPrefixClass.SomeExtremelyLongConstantNameVariantThatIsReallyQuiteLongIndeedAndLonger
                )
                .build();
    }
}

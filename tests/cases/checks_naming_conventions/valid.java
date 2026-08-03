package com.example;

class UserService {
    static final int MAX_RETRY = 5;
    private final String userName;
    private StatusEnum status;

    UserService(String userName) {
        this.userName = userName;
    }

    String getUserName() {
        return userName;
    }
}

enum StatusEnum {
    ACTIVE,
    DISABLED
}
